use pappaya_diag::{Code, Diagnostic, Span, diag};

use crate::ast::{Block, Expr, ExprKind, Item, Stmt, StmtKind};

pub const MAX_NESTING: usize = 100;

const RED_ZONE: usize = 128 * 1024;
const STACK_GROWTH: usize = 4 * 1024 * 1024;

pub fn deep<T>(work: impl FnOnce() -> T) -> T {
    stacker::maybe_grow(RED_ZONE, STACK_GROWTH, work)
}

pub(crate) enum Node<'a> {
    Block(&'a Block),
    Stmt(&'a Stmt),
    Expr(&'a Expr),
}

impl<'a> Node<'a> {
    fn span(&self) -> Span {
        match self {
            Node::Block(block) => block.span,
            Node::Stmt(stmt) => stmt.span,
            Node::Expr(expr) => expr.span,
        }
    }

    fn children(&self, out: &mut Vec<Node<'a>>) {
        match self {
            Node::Block(block) => out.extend(block.stmts.iter().map(Node::Stmt)),
            Node::Stmt(stmt) => stmt_children(stmt, out),
            Node::Expr(expr) => expr_children(expr, out),
        }
    }
}

fn stmt_children<'a>(stmt: &'a Stmt, out: &mut Vec<Node<'a>>) {
    match &stmt.kind {
        StmtKind::Let { value, .. } | StmtKind::Expr(value) | StmtKind::Return(Some(value)) => {
            out.push(Node::Expr(value))
        }
        StmtKind::Return(None) => {}
        StmtKind::Assign { target, value } => {
            out.extend([Node::Expr(target), Node::Expr(value)]);
        }
        StmtKind::If { arms, otherwise } => {
            for (condition, body) in arms {
                out.extend([Node::Expr(condition), Node::Block(body)]);
            }
            out.extend(otherwise.iter().map(Node::Block));
        }
        StmtKind::While { cond, body } => out.extend([Node::Expr(cond), Node::Block(body)]),
        StmtKind::For { iter, body, .. } => out.extend([Node::Expr(iter), Node::Block(body)]),
        StmtKind::Match { scrutinee, cases } => {
            out.push(Node::Expr(scrutinee));
            out.extend(cases.iter().map(|case| Node::Block(&case.body)));
        }
    }
}

pub(crate) fn expr_children<'a>(expr: &'a Expr, out: &mut Vec<Node<'a>>) {
    match &expr.kind {
        ExprKind::Lit(_) | ExprKind::Name(_) | ExprKind::Constant(_) | ExprKind::None => {}
        ExprKind::Unary { operand: inner, .. }
        | ExprKind::Field { base: inner, .. }
        | ExprKind::Try(inner)
        | ExprKind::Wrapped { value: inner, .. } => out.push(Node::Expr(inner)),
        ExprKind::Binary { left, right, .. } => out.extend([Node::Expr(left), Node::Expr(right)]),
        ExprKind::Index { base, index } => out.extend([Node::Expr(base), Node::Expr(index)]),
        ExprKind::Call { args, .. } => out.extend(args.iter().map(|arg| Node::Expr(&arg.value))),
        ExprKind::Record { fields, .. } => {
            out.extend(fields.iter().map(|(_, value)| Node::Expr(value)))
        }
        ExprKind::Variant { args, .. } | ExprKind::List(args) => {
            out.extend(args.iter().map(Node::Expr))
        }
    }
}

fn earliest(spans: impl Iterator<Item = Span>) -> Option<Span> {
    spans.min_by_key(|span| span.reading_order())
}

fn first_too_deep(root: Node<'_>) -> Option<Span> {
    let mut level = vec![root];
    for _ in 0..MAX_NESTING {
        let mut next = Vec::new();
        for node in &level {
            node.children(&mut next);
        }
        if next.is_empty() {
            return None;
        }
        level = next;
    }
    earliest(level.iter().map(Node::span))
}

fn root(item: &Item) -> Option<Node<'_>> {
    match item {
        Item::Function(function) => Some(Node::Block(&function.body)),
        Item::Const(constant) => Some(Node::Expr(&constant.value)),
        Item::Struct(_) | Item::Enum(_) => None,
    }
}

pub fn levels(item: &Item) -> Vec<(Span, usize)> {
    let mut out = Vec::new();
    let mut level: Vec<Node<'_>> = root(item).into_iter().collect();
    let mut depth = 1;
    while !level.is_empty() {
        let mut next = Vec::new();
        for node in &level {
            out.push((node.span(), depth));
            node.children(&mut next);
        }
        level = next;
        depth += 1;
    }
    out
}

pub fn check_nesting(item: &Item) -> Result<(), Diagnostic> {
    let Some(root) = root(item) else {
        return Ok(());
    };
    match first_too_deep(root) {
        None => Ok(()),
        Some(span) => Err(diag(
            Code::NestedTooDeeply,
            span,
            format!(
                "this is nested more than {MAX_NESTING} levels deep; split it into smaller functions or `let` steps"
            ),
        )),
    }
}
