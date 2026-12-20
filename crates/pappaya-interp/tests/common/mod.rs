use pappaya_diag::Span;
use pappaya_resolved::{Expr, Stmt};

pub fn returned(value: Option<Expr>) -> Stmt {
    Stmt::Return {
        value,
        span: Span::file_start(),
    }
}
