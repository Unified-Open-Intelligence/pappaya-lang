use std::collections::HashMap;

use pappaya_check::resolved::{
    self, Arg, Arith, Expr, ExprKind, FloatArith, Operation, Place, Step, Stmt,
};
use pappaya_syntax::ast;

use crate::map::{self, Note, REMAINDER_OF_DECIMALS, UNSAID_REMAINDER};
use crate::refusal::{GCode, Refusal};
use crate::text::Text;

pub fn unfit_notes(
    text: &Text,
    notes: &[(u32, Note)],
    program: &resolved::Program,
) -> Vec<Refusal> {
    let mut refusals = Vec::new();
    for function in program.functions() {
        each_expr(&function.body.statements, &mut |expr| {
            if let Some(refusal) = refused(text, notes, expr) {
                refusals.push(refusal);
            }
        });
    }
    refusals
}

pub fn typed(program: &ast::Program) -> HashMap<u32, bool> {
    pappaya_check::check(program)
        .map(|resolved| kinds_of(&resolved))
        .unwrap_or_default()
}

pub fn kinds_of(resolved: &resolved::Program) -> HashMap<u32, bool> {
    let mut typed = HashMap::new();
    for function in resolved.functions() {
        each_expr(&function.body.statements, &mut |expr| {
            let whole = match &expr.kind {
                ExprKind::Binary {
                    operation: Operation::IntArith(Arith::Div),
                    ..
                } => true,
                ExprKind::Binary {
                    operation: Operation::FloatArith(FloatArith::Div),
                    ..
                } => false,
                _ => return,
            };
            typed.insert(expr.span.node, whole);
        });
    }
    typed
}

fn refused(text: &Text, notes: &[(u32, Note)], expr: &Expr) -> Option<Refusal> {
    let ExprKind::Binary { operation, .. } = &expr.kind else {
        return None;
    };
    let (dropping, after) = notes.iter().find_map(|(origin, note)| match note {
        Note::Divided { dropping, after } if *origin == expr.span.origin => {
            Some((*dropping, *after))
        }
        _ => None,
    })?;
    let (code, message, candidates) = match (operation, dropping) {
        (Operation::IntArith(Arith::Div), false) => (
            GCode::G0009,
            UNSAID_REMAINDER,
            map::remainder_note_after(after),
        ),
        (Operation::FloatArith(FloatArith::Div), true) => {
            (GCode::G0003, REMAINDER_OF_DECIMALS, Vec::new())
        }
        _ => return None,
    };
    let sentence = text.sentences.get(map::span_sentence(expr.span)?)?;
    Some(Refusal::at_sentence(code, sentence, message).trying(candidates))
}

fn each_expr(stmts: &[Stmt], visit: &mut dyn FnMut(&Expr)) {
    for stmt in stmts {
        match stmt {
            Stmt::Let { value, .. } | Stmt::Expr(value) => walk(value, visit),
            Stmt::Assign { target, value } => {
                place(target, visit);
                walk(value, visit);
            }
            Stmt::Return { value, .. } => value.iter().for_each(|v| walk(v, visit)),
            Stmt::If {
                arms, otherwise, ..
            } => {
                for (cond, body) in arms {
                    walk(cond, visit);
                    each_expr(body, visit);
                }
                each_expr(otherwise, visit);
            }
            Stmt::While { condition, body } => {
                walk(condition, visit);
                each_expr(body, visit);
            }
            Stmt::For { list, body, .. } => {
                walk(list, visit);
                each_expr(body, visit);
            }
            Stmt::Match { scrutinee, cases } => {
                walk(scrutinee, visit);
                cases.iter().for_each(|case| each_expr(&case.body, visit));
            }
        }
    }
}

fn place(target: &Place, visit: &mut dyn FnMut(&Expr)) {
    for step in &target.steps {
        if let Step::Index(index) = step {
            walk(index, visit);
        }
    }
}

fn walk(expr: &Expr, visit: &mut dyn FnMut(&Expr)) {
    pappaya_syntax::deep(|| {
        visit(expr);
        match &expr.kind {
            ExprKind::Literal(_) | ExprKind::Local(_) | ExprKind::None => {}
            ExprKind::Negate(_, value)
            | ExprKind::Not(value)
            | ExprKind::Try(value)
            | ExprKind::Field { record: value, .. }
            | ExprKind::Wrapped { value, .. } => walk(value, visit),
            ExprKind::Binary { left, right, .. } => {
                walk(left, visit);
                walk(right, visit);
            }
            ExprKind::Index { list, index } => {
                walk(list, visit);
                walk(index, visit);
            }
            ExprKind::Call { args, .. } => {
                for arg in args {
                    match arg {
                        Arg::Value(value) => walk(value, visit),
                        Arg::Inout(target) => place(target, visit),
                    }
                }
            }
            ExprKind::Record { fields, .. } => fields.iter().for_each(|(_, v)| walk(v, visit)),
            ExprKind::Variant { values, .. } | ExprKind::List(values) => {
                values.iter().for_each(|v| walk(v, visit))
            }
        }
    })
}
