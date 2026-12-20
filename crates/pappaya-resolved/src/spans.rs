use pappaya_diag::Span;
use pappaya_syntax::deep;

use crate::{Arg, Block, Expr, ExprKind, Place, Program, Step, Stmt};

impl Program {
    pub fn respanned(mut self, mut each: impl FnMut(Span) -> Span) -> Program {
        for record in &mut self.records {
            record.span = record.span.map(&mut each);
        }
        for choice in &mut self.choices {
            choice.span = choice.span.map(&mut each);
        }
        for function in &mut self.functions {
            function.span = each(function.span);
            block(&mut function.body, &mut each);
        }
        self
    }
}

fn block(block: &mut Block, each: &mut impl FnMut(Span) -> Span) {
    deep(|| {
        block
            .statements
            .iter_mut()
            .for_each(|statement| stmt(statement, each))
    });
}

fn stmt(statement: &mut Stmt, each: &mut impl FnMut(Span) -> Span) {
    match statement {
        Stmt::Let { value, .. } | Stmt::Expr(value) => expr(value, each),
        Stmt::Assign { target, value } => {
            place(target, each);
            expr(value, each);
        }
        Stmt::Return { value, span } => {
            *span = each(*span);
            value.iter_mut().for_each(|value| expr(value, each));
        }
        Stmt::If {
            arms,
            otherwise,
            otherwise_at,
        } => {
            for (condition, body) in arms {
                expr(condition, each);
                block(body, each);
            }
            *otherwise_at = otherwise_at.map(&mut *each);
            block(otherwise, each);
        }
        Stmt::While {
            condition: value,
            body,
        }
        | Stmt::For {
            list: value, body, ..
        } => {
            expr(value, each);
            block(body, each);
        }
        Stmt::Match { scrutinee, cases } => {
            expr(scrutinee, each);
            for case in cases {
                case.span = each(case.span);
                block(&mut case.body, each);
            }
        }
    }
}

fn place(place: &mut Place, each: &mut impl FnMut(Span) -> Span) {
    for step in &mut place.steps {
        if let Step::Index(index) = step {
            expr(index, each);
        }
    }
}

fn expr(value: &mut Expr, each: &mut impl FnMut(Span) -> Span) {
    value.span = each(value.span);
    deep(|| expr_kind(&mut value.kind, each));
}

fn expr_kind(kind: &mut ExprKind, each: &mut impl FnMut(Span) -> Span) {
    match kind {
        ExprKind::Literal(_) | ExprKind::Local(_) | ExprKind::None => {}
        ExprKind::Negate(_, operand)
        | ExprKind::Not(operand)
        | ExprKind::Try(operand)
        | ExprKind::Field {
            record: operand, ..
        }
        | ExprKind::Wrapped { value: operand, .. } => expr(operand, each),
        ExprKind::Binary { left, right, .. }
        | ExprKind::Index {
            list: left,
            index: right,
        } => {
            expr(left, each);
            expr(right, each);
        }
        ExprKind::Call { args, .. } => args.iter_mut().for_each(|arg| match arg {
            Arg::Value(value) => expr(value, each),
            Arg::Inout(target) => place(target, each),
        }),
        ExprKind::Record { fields, .. } => {
            fields.iter_mut().for_each(|(_, value)| expr(value, each))
        }
        ExprKind::Variant { values, .. } | ExprKind::List(values) => {
            values.iter_mut().for_each(|value| expr(value, each))
        }
    }
}
