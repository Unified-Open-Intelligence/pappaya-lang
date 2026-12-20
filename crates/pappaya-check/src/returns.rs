use pappaya_syntax::ast::{Block, Stmt, StmtKind};

pub(crate) fn always_returns(block: &Block) -> bool {
    block.stmts.iter().any(statement_returns)
}

fn statement_returns(statement: &Stmt) -> bool {
    match &statement.kind {
        StmtKind::Return(_) => true,
        StmtKind::If {
            arms,
            otherwise: Some(otherwise),
        } => arms.iter().all(|(_, body)| always_returns(body)) && always_returns(otherwise),
        StmtKind::Match { cases, .. } => {
            !cases.is_empty() && cases.iter().all(|case| always_returns(&case.body))
        }
        StmtKind::If {
            otherwise: None, ..
        }
        | StmtKind::While { .. }
        | StmtKind::For { .. }
        | StmtKind::Let { .. }
        | StmtKind::Assign { .. }
        | StmtKind::Expr(_) => false,
    }
}
