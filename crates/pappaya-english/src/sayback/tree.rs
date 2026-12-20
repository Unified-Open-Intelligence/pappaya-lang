use pappaya_syntax::ast::{Expr, ExprKind, Lit, Pattern, Stmt, StmtKind};
use pappaya_syntax::deep;

pub(super) fn all_stmts(stmts: &[Stmt]) -> Vec<&Stmt> {
    let mut out = Vec::new();
    push_stmts(stmts, &mut out);
    out
}

fn push_stmts<'a>(stmts: &'a [Stmt], out: &mut Vec<&'a Stmt>) {
    for stmt in stmts {
        out.push(stmt);
        deep(|| {
            for block in inner_blocks(stmt) {
                push_stmts(block, out);
            }
        });
    }
}

pub(super) fn inner_blocks(stmt: &Stmt) -> Vec<&[Stmt]> {
    match &stmt.kind {
        StmtKind::If { arms, otherwise } => arms
            .iter()
            .map(|(_, body)| body.stmts.as_slice())
            .chain(otherwise.iter().map(|body| body.stmts.as_slice()))
            .collect(),
        StmtKind::While { body, .. } | StmtKind::For { body, .. } => vec![body.stmts.as_slice()],
        StmtKind::Match { cases, .. } => cases
            .iter()
            .map(|case| case.body.stmts.as_slice())
            .collect(),
        _ => Vec::new(),
    }
}

pub(super) fn stmt_exprs(stmt: &Stmt) -> Vec<&Expr> {
    match &stmt.kind {
        StmtKind::Let { value, .. } | StmtKind::Expr(value) | StmtKind::Return(Some(value)) => {
            vec![value]
        }
        StmtKind::Return(None) => Vec::new(),
        StmtKind::Assign { target, value } => vec![target, value],
        StmtKind::If { arms, .. } => arms.iter().map(|(cond, _)| cond).collect(),
        StmtKind::While { cond, .. } => vec![cond],
        StmtKind::For { iter, .. } => vec![iter],
        StmtKind::Match { scrutinee, .. } => vec![scrutinee],
    }
}

pub(super) fn subexprs(expr: &Expr) -> Vec<&Expr> {
    let mut out = Vec::new();
    push_exprs(expr, &mut out);
    out
}

fn push_exprs<'a>(expr: &'a Expr, out: &mut Vec<&'a Expr>) {
    out.push(expr);
    deep(|| {
        for child in children(expr) {
            push_exprs(child, out);
        }
    });
}

fn children(expr: &Expr) -> Vec<&Expr> {
    match &expr.kind {
        ExprKind::Unary { operand, .. } => vec![operand],
        ExprKind::Binary { left, right, .. } => vec![left, right],
        ExprKind::Field { base, .. } => vec![base],
        ExprKind::Index { base, index } => vec![base, index],
        ExprKind::Try(inner) => vec![inner],
        ExprKind::Wrapped { value, .. } => vec![value],
        ExprKind::Call { args, .. } => args.iter().map(|arg| &arg.value).collect(),
        ExprKind::Record { fields, .. } => fields.iter().map(|(_, value)| value).collect(),
        ExprKind::Variant { args, .. } | ExprKind::List(args) => args.iter().collect(),
        ExprKind::Lit(_) | ExprKind::Name(_) | ExprKind::Constant(_) | ExprKind::None => Vec::new(),
    }
}

pub(super) fn exprs_in(stmts: &[Stmt]) -> Vec<&Expr> {
    all_stmts(stmts)
        .into_iter()
        .flat_map(stmt_exprs)
        .flat_map(subexprs)
        .collect()
}

pub(super) fn pattern_binds(pattern: &Pattern) -> Vec<&str> {
    match pattern {
        Pattern::Wrapped {
            bind: Some(bind), ..
        } => vec![bind.text.as_str()],
        Pattern::Variant { binds, .. } => binds
            .iter()
            .flatten()
            .map(|bind| bind.text.as_str())
            .collect(),
        _ => Vec::new(),
    }
}

pub(super) fn name_uses(stmts: &[Stmt]) -> Vec<&str> {
    let mut out = Vec::new();
    for stmt in all_stmts(stmts) {
        match &stmt.kind {
            StmtKind::Let { name, .. } => out.push(name.text.as_str()),
            StmtKind::For { var, .. } => out.push(var.text.as_str()),
            StmtKind::Match { cases, .. } => {
                out.extend(cases.iter().flat_map(|case| pattern_binds(&case.pattern)))
            }
            _ => {}
        }
        let exprs = stmt_exprs(stmt).into_iter().flat_map(subexprs);
        out.extend(exprs.filter_map(name_of));
    }
    out
}

pub(super) fn name_of(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Name(name) | ExprKind::Constant(name) => Some(name.text.as_str()),
        _ => None,
    }
}

pub(super) fn is_name(expr: &Expr, name: &str) -> bool {
    name_of(expr) == Some(name)
}

pub(super) fn call_of(expr: &Expr) -> Option<(&str, Vec<&Expr>)> {
    match &expr.kind {
        ExprKind::Call { callee, args } => Some((
            callee.text.as_str(),
            args.iter().map(|arg| &arg.value).collect(),
        )),
        _ => None,
    }
}

pub(super) fn is_call_to(expr: &Expr, name: &str) -> bool {
    call_of(expr).is_some_and(|(callee, _)| callee == name)
}

pub(super) fn tried_call(expr: &Expr) -> Option<(&Expr, &str, Vec<&Expr>)> {
    let ExprKind::Try(inner) = &expr.kind else {
        return None;
    };
    let (callee, args) = call_of(inner)?;
    Some((inner, callee, args))
}

pub(super) fn is_unit_lit(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::Lit(Lit::Unit))
}

pub(super) fn root_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Field { base, .. } | ExprKind::Index { base, .. } => root_name(base),
        _ => name_of(expr),
    }
}

pub(super) fn positions_simple(place: &Expr) -> bool {
    match &place.kind {
        ExprKind::Field { base, .. } => positions_simple(base),
        ExprKind::Index { base, index } => {
            let simple =
                matches!(index.kind, ExprKind::Lit(Lit::Int(_))) || name_of(index).is_some();
            simple && positions_simple(base)
        }
        _ => true,
    }
}

pub(super) fn mentions(expr: &Expr, name: Option<&str>) -> bool {
    name.is_some_and(|name| subexprs(expr).into_iter().any(|e| is_name(e, name)))
}

pub(super) fn same(a: &Expr, b: &Expr) -> bool {
    deep(|| same_kind(&a.kind, &b.kind))
}

fn same_all<'a>(
    a: impl ExactSizeIterator<Item = &'a Expr>,
    b: impl ExactSizeIterator<Item = &'a Expr>,
) -> bool {
    a.len() == b.len() && a.zip(b).all(|(x, y)| same(x, y))
}

fn same_kind(a: &ExprKind, b: &ExprKind) -> bool {
    use ExprKind as K;
    match (a, b) {
        (K::Lit(x), K::Lit(y)) => x == y,
        (K::Name(x), K::Name(y)) | (K::Constant(x), K::Constant(y)) => x.text == y.text,
        (
            K::Unary { op, operand },
            K::Unary {
                op: op2,
                operand: operand2,
            },
        ) => op == op2 && same(operand, operand2),
        (
            K::Binary { op, left, right },
            K::Binary {
                op: op2,
                left: left2,
                right: right2,
            },
        ) => op == op2 && same(left, left2) && same(right, right2),
        (
            K::Field { base, name },
            K::Field {
                base: base2,
                name: name2,
            },
        ) => name.text == name2.text && same(base, base2),
        (
            K::Index { base, index },
            K::Index {
                base: base2,
                index: index2,
            },
        ) => same(base, base2) && same(index, index2),
        (K::Try(x), K::Try(y)) => same(x, y),
        (
            K::Call { callee, args },
            K::Call {
                callee: callee2,
                args: args2,
            },
        ) => {
            callee.text == callee2.text
                && same_all(
                    args.iter().map(|a| &a.value),
                    args2.iter().map(|a| &a.value),
                )
        }
        (
            K::Record { name, fields },
            K::Record {
                name: name2,
                fields: fields2,
            },
        ) => {
            name.text == name2.text
                && fields.len() == fields2.len()
                && fields
                    .iter()
                    .zip(fields2)
                    .all(|((f, v), (f2, v2))| f.text == f2.text && same(v, v2))
        }
        (K::None, K::None) => true,
        (
            K::Wrapped { wrapper, value },
            K::Wrapped {
                wrapper: wrapper2,
                value: value2,
            },
        ) => wrapper == wrapper2 && same(value, value2),
        (
            K::Variant {
                choice,
                option,
                args,
            },
            K::Variant {
                choice: choice2,
                option: option2,
                args: args2,
            },
        ) => {
            choice.text == choice2.text
                && option.text == option2.text
                && same_all(args.iter(), args2.iter())
        }
        (K::List(x), K::List(y)) => same_all(x.iter(), y.iter()),
        _ => false,
    }
}
