use std::collections::HashSet;

use pappaya_check::resolved::{Arg, Block, Expr, ExprKind, LocalId, Place, Step, Stmt};

use crate::flow::{Flow, reassigns_itself};

#[derive(Debug, Default)]
pub struct Usage {
    named: HashSet<LocalId>,
    changed: HashSet<LocalId>,
    calls: bool,
}

impl Usage {
    pub fn of(flow: &Flow, body: &Block) -> Usage {
        let mut usage = Usage::default();
        usage.block(flow, body);
        usage
    }

    pub fn is_named(&self, local: LocalId) -> bool {
        self.named.contains(&local)
    }

    pub fn is_changed(&self, local: LocalId) -> bool {
        self.changed.contains(&local)
    }

    pub fn calls(&self) -> bool {
        self.calls
    }

    fn block(&mut self, flow: &Flow, block: &Block) {
        for statement in flow.live(block) {
            self.statement(flow, statement);
        }
    }

    fn statement(&mut self, flow: &Flow, statement: &Stmt) {
        match statement {
            Stmt::Let { value, .. } => self.expr(value),
            Stmt::Assign { target, value } if reassigns_itself(target, value) => {}
            Stmt::Assign { target, value } => {
                self.place(target);
                self.changed.insert(target.root);
                self.expr(value);
            }
            Stmt::Return { value, .. } => value.iter().for_each(|value| self.expr(value)),
            Stmt::If {
                arms, otherwise, ..
            } => {
                for (condition, body) in arms {
                    self.expr(condition);
                    self.block(flow, body);
                }
                self.block(flow, otherwise);
            }
            Stmt::While { condition, body } => {
                self.expr(condition);
                self.block(flow, body);
            }
            Stmt::For { item, list, body } => {
                self.expr(list);
                if let Some(body) = flow.loop_body(*item, list, body) {
                    self.block(flow, body);
                }
            }
            Stmt::Match { scrutinee, cases } => {
                self.expr(scrutinee);
                for case in flow.reachable(scrutinee, cases) {
                    match flow.never_bound(&case.pattern) {
                        Some(local) => {
                            self.named.insert(local);
                        }
                        None => self.block(flow, &case.body),
                    }
                }
            }
            Stmt::Expr(expr) => self.expr(expr),
        }
    }

    fn place(&mut self, place: &Place) {
        self.named.insert(place.root);
        for step in &place.steps {
            if let Step::Index(index) = step {
                self.expr(index);
            }
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Literal(_) | ExprKind::None => {}
            ExprKind::Local(local) => {
                self.named.insert(*local);
            }
            ExprKind::Negate(_, inner)
            | ExprKind::Not(inner)
            | ExprKind::Try(inner)
            | ExprKind::Field { record: inner, .. }
            | ExprKind::Wrapped { value: inner, .. } => self.expr(inner),
            ExprKind::Binary { left, right, .. }
            | ExprKind::Index {
                list: left,
                index: right,
            } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::Call { args, .. } => {
                self.calls = true;
                for arg in args {
                    match arg {
                        Arg::Value(value) => self.expr(value),
                        Arg::Inout(place) => {
                            self.place(place);
                            self.changed.insert(place.root);
                        }
                    }
                }
            }
            ExprKind::Record { fields, .. } => {
                fields.iter().for_each(|(_, value)| self.expr(value))
            }
            ExprKind::Variant { values: items, .. } | ExprKind::List(items) => {
                items.iter().for_each(|item| self.expr(item));
            }
        }
    }
}

pub fn changes_something(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Literal(_) | ExprKind::None | ExprKind::Local(_) => false,
        ExprKind::Negate(_, inner)
        | ExprKind::Not(inner)
        | ExprKind::Try(inner)
        | ExprKind::Field { record: inner, .. }
        | ExprKind::Wrapped { value: inner, .. } => changes_something(inner),
        ExprKind::Binary { left, right, .. }
        | ExprKind::Index {
            list: left,
            index: right,
        } => changes_something(left) || changes_something(right),
        ExprKind::Call { args, .. } => args.iter().any(|arg| match arg {
            Arg::Value(value) => changes_something(value),
            Arg::Inout(_) => true,
        }),
        ExprKind::Record { fields, .. } => fields.iter().any(|(_, value)| changes_something(value)),
        ExprKind::Variant { values: items, .. } | ExprKind::List(items) => {
            items.iter().any(changes_something)
        }
    }
}
