use pappaya_check::resolved::{Block, Case, Expr, ExprKind, Lit, Pattern, Place, Stmt, Ty};

use crate::code::pattern_literal;
use crate::settle::Settled;
use crate::types::Types;

pub struct Flow<'t, 'p> {
    types: &'t Types<'p>,
    settled: Settled<'p>,
}

#[derive(PartialEq)]
enum CaseKey {
    Literal(String),
    None,
    Wrapper(&'static str),
    Option(usize),
}

pub fn reassigns_itself(target: &Place, value: &Expr) -> bool {
    target.steps.is_empty() && value.kind == ExprKind::Local(target.root)
}

pub fn is_true(condition: &Expr) -> bool {
    condition.kind == ExprKind::Literal(Lit::Bool(true))
}

fn case_key(pattern: &Pattern) -> Option<CaseKey> {
    match pattern {
        Pattern::Wildcard | Pattern::Literal(Lit::Float(_)) => None,
        Pattern::Literal(literal) => Some(CaseKey::Literal(pattern_literal(literal))),
        Pattern::None => Some(CaseKey::None),
        Pattern::Wrapped { wrapper, .. } => Some(CaseKey::Wrapper(wrapper.name())),
        Pattern::Variant { option, .. } => Some(CaseKey::Option(*option)),
    }
}

impl<'t, 'p> Flow<'t, 'p> {
    pub fn new(types: &'t Types<'p>, settled: Settled<'p>) -> Flow<'t, 'p> {
        Flow { types, settled }
    }

    pub fn ty<'e>(&'e self, expr: &'e Expr) -> &'e Ty {
        self.settled.ty(expr)
    }

    fn options_of(&self, ty: &Ty) -> Option<usize> {
        match ty {
            Ty::Unit => Some(1),
            Ty::Bool | Ty::Option(_) | Ty::Result(..) => Some(2),
            Ty::Choice(declared) => Some(self.types.program().choice(declared).options.len()),
            _ => None,
        }
    }

    pub fn reachable<'c>(&self, scrutinee: &Expr, cases: &'c [Case]) -> Vec<&'c Case> {
        let total = self.options_of(self.ty(scrutinee));
        let mut covered: Vec<CaseKey> = Vec::new();
        let mut kept = Vec::new();
        for case in cases {
            match case_key(&case.pattern) {
                Some(key) if covered.contains(&key) => continue,
                Some(key) => covered.push(key),
                None => {}
            }
            kept.push(case);
            let wildcard = matches!(case.pattern, Pattern::Wildcard);
            if wildcard || total.is_some_and(|total| covered.len() >= total) {
                break;
            }
        }
        kept
    }

    pub fn live<'b>(&self, block: &'b Block) -> &'b [Stmt] {
        let end = block
            .iter()
            .position(|statement| self.never_falls_through(statement))
            .map_or(block.len(), |last| last + 1);
        &block[..end]
    }

    fn never_falls_through(&self, statement: &Stmt) -> bool {
        match statement {
            Stmt::Return { .. } => true,
            Stmt::While { condition, .. } => is_true(condition),
            Stmt::If {
                arms, otherwise, ..
            } => {
                !otherwise.is_empty()
                    && arms
                        .iter()
                        .all(|(_, body)| self.block_never_falls_through(body))
                    && self.block_never_falls_through(otherwise)
            }
            Stmt::Match { scrutinee, cases } => {
                let reachable = self.reachable(scrutinee, cases);
                !reachable.is_empty()
                    && reachable
                        .iter()
                        .all(|case| self.block_never_falls_through(&case.body))
            }
            Stmt::For { .. } | Stmt::Let { .. } | Stmt::Assign { .. } | Stmt::Expr(_) => false,
        }
    }

    fn block_never_falls_through(&self, block: &Block) -> bool {
        block
            .iter()
            .any(|statement| self.never_falls_through(statement))
    }
}
