use std::collections::HashMap;

use pappaya_syntax::ast::{Arg, Block, Expr, ExprKind, FnDef, Item, Program, StmtKind, TypeExpr};

const HANDLES: [&str; 4] = ["Stdin", "Stdout", "Stderr", "Fs"];
const ARGUMENTS: &str = "the arguments of main";

fn handle_type(ty: &TypeExpr) -> Option<&'static str> {
    if !ty.args.is_empty() {
        return None;
    }
    HANDLES.into_iter().find(|h| *h == ty.name.text)
}

pub fn same_program(a: &Program, b: &Program) -> bool {
    canonical(a) == canonical(b)
}

pub fn canonical(program: &Program) -> String {
    let handle_slots: HashMap<String, Vec<bool>> = program
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Function(f) => Some((
                f.name.text.clone(),
                f.params
                    .iter()
                    .map(|p| handle_type(&p.ty).is_some())
                    .collect(),
            )),
            _ => None,
        })
        .collect();
    let mut rendered: Vec<String> = program
        .items
        .iter()
        .map(|item| {
            let mut item = item.clone();
            if let Item::Function(f) = &mut item {
                normalize_function(f, &handle_slots);
            }
            pappaya_syntax::render(&Program { items: vec![item] })
        })
        .collect();
    rendered.sort();
    rendered.join("\n")
}

struct Names {
    handles: HashMap<String, &'static str>,
    arguments: Option<String>,
}

fn normalize_function(f: &mut FnDef, slots: &HashMap<String, Vec<bool>>) {
    let handles: HashMap<String, &'static str> = f
        .params
        .iter()
        .filter_map(|p| handle_type(&p.ty).map(|h| (p.name.text.clone(), h)))
        .collect();
    f.params.retain(|p| handle_type(&p.ty).is_none());
    let mut arguments = None;
    if f.name.text == "main"
        && let Some(param) = f.params.first()
    {
        arguments = Some(param.name.text.clone());
    }
    let names = Names { handles, arguments };
    if let Some(TypeExpr { name, args, .. }) = &f.ret
        && name.text == "Unit"
        && args.is_empty()
    {
        f.ret = None;
    }
    let used = pappaya_syntax::deep(|| normalize_block(&mut f.body, &names, slots));
    if let Some(param) = f.params.first_mut().filter(|_| names.arguments.is_some()) {
        param.name.text = ARGUMENTS.to_string();
        if !used {
            f.params.clear();
        }
    }
}

fn normalize_block(block: &mut Block, names: &Names, slots: &HashMap<String, Vec<bool>>) -> bool {
    let mut used = false;
    for stmt in &mut block.stmts {
        used |= match &mut stmt.kind {
            StmtKind::Let { value, .. } => normalize_expr(value, names, slots),
            StmtKind::Assign { target, value } => {
                normalize_expr(target, names, slots) | normalize_expr(value, names, slots)
            }
            StmtKind::Return(value) => value
                .as_mut()
                .is_some_and(|v| normalize_expr(v, names, slots)),
            StmtKind::If { arms, otherwise } => {
                flatten_else_if(arms, otherwise);
                let mut u = false;
                for (cond, body) in arms.iter_mut() {
                    u |= normalize_expr(cond, names, slots);
                    u |= normalize_block(body, names, slots);
                }
                if let Some(body) = otherwise {
                    u |= normalize_block(body, names, slots);
                }
                u
            }
            StmtKind::While { cond, body } => {
                normalize_expr(cond, names, slots) | normalize_block(body, names, slots)
            }
            StmtKind::For { iter, body, .. } => {
                normalize_expr(iter, names, slots) | normalize_block(body, names, slots)
            }
            StmtKind::Match { scrutinee, cases } => {
                let mut u = normalize_expr(scrutinee, names, slots);
                for case in cases {
                    u |= normalize_block(&mut case.body, names, slots);
                }
                u
            }
            StmtKind::Expr(value) => normalize_expr(value, names, slots),
        };
    }
    used
}

fn flatten_else_if(arms: &mut Vec<(Expr, Block)>, otherwise: &mut Option<Block>) {
    loop {
        let Some(block) = otherwise.take() else {
            return;
        };
        if let [single] = block.stmts.as_slice()
            && let StmtKind::If {
                arms: inner,
                otherwise: inner_otherwise,
            } = &single.kind
        {
            arms.extend(inner.iter().cloned());
            *otherwise = inner_otherwise.clone();
            continue;
        }
        *otherwise = Some(block);
        return;
    }
}

fn normalize_expr(expr: &mut Expr, names: &Names, slots: &HashMap<String, Vec<bool>>) -> bool {
    match &mut expr.kind {
        ExprKind::Name(ident) => {
            if let Some(h) = names.handles.get(&ident.text) {
                ident.text = h.to_string();
                false
            } else if names.arguments.as_deref() == Some(ident.text.as_str()) {
                ident.text = ARGUMENTS.to_string();
                true
            } else {
                false
            }
        }
        ExprKind::Lit(_) | ExprKind::Constant(_) | ExprKind::None => false,
        ExprKind::Unary { operand, .. } => normalize_expr(operand, names, slots),
        ExprKind::Binary { left, right, .. } => {
            normalize_expr(left, names, slots) | normalize_expr(right, names, slots)
        }
        ExprKind::Field { base, .. } => normalize_expr(base, names, slots),
        ExprKind::Index { base, index } => {
            normalize_expr(base, names, slots) | normalize_expr(index, names, slots)
        }
        ExprKind::Try(inner) => normalize_expr(inner, names, slots),
        ExprKind::Wrapped { value, .. } => normalize_expr(value, names, slots),
        ExprKind::Call { callee, args } => {
            if let Some(handle_params) = slots.get(&callee.text) {
                let kept: Vec<Arg> = args
                    .drain(..)
                    .enumerate()
                    .filter(|(i, _)| !handle_params.get(*i).copied().unwrap_or(false))
                    .map(|(_, a)| a)
                    .collect();
                *args = kept;
            }
            args.iter_mut()
                .fold(false, |u, a| normalize_expr(&mut a.value, names, slots) | u)
        }
        ExprKind::Record { fields, .. } => fields
            .iter_mut()
            .fold(false, |u, (_, v)| normalize_expr(v, names, slots) | u),
        ExprKind::Variant { args, .. } | ExprKind::List(args) => args
            .iter_mut()
            .fold(false, |u, a| normalize_expr(a, names, slots) | u),
    }
}
