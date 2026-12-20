use std::collections::{HashMap, HashSet};

use pappaya_check::resolved::{
    Arg, Block, Case, Expr, ExprKind, LocalId, Pattern, Place, Step, Stmt,
};

use crate::flow::{Flow, is_true, reassigns_itself};
use crate::types::Types;

type Live = HashSet<LocalId>;

#[derive(Debug, Default)]
pub struct Moves {
    moved: HashSet<*const Expr>,
    stored_back: HashSet<*const Expr>,
}

impl Moves {
    pub fn of(flow: &Flow, owned: &[bool], body: &Block) -> Moves {
        let mut walk = Walk {
            flow,
            owned,
            moves: Moves::default(),
        };
        walk.block(body, &Live::new());
        walk.moves
    }

    pub fn moves(&self, read: &Expr) -> bool {
        self.moved.contains(&std::ptr::from_ref(read))
    }

    pub fn stores_back(&self, value: &Expr) -> bool {
        self.stored_back.contains(&std::ptr::from_ref(value))
    }
}

#[derive(Default)]
struct Mentions<'e> {
    counts: HashMap<LocalId, usize>,
    reads: Vec<(&'e Expr, LocalId)>,
}

impl<'e> Mentions<'e> {
    fn local(&mut self, local: LocalId) {
        *self.counts.entry(local).or_default() += 1;
    }

    fn place(&mut self, place: &'e Place) {
        self.local(place.root);
        for step in &place.steps {
            if let Step::Index(index) = step {
                self.expr(index);
            }
        }
    }

    fn expr(&mut self, expr: &'e Expr) {
        match &expr.kind {
            ExprKind::Literal(_) | ExprKind::None => {}
            ExprKind::Local(local) => {
                self.local(*local);
                self.reads.push((expr, *local));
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
                for arg in args {
                    match arg {
                        Arg::Value(value) => self.expr(value),
                        Arg::Inout(place) => self.place(place),
                    }
                }
            }
            ExprKind::Record { fields, .. } => {
                fields.iter().for_each(|(_, value)| self.expr(value));
            }
            ExprKind::Variant { values: items, .. } | ExprKind::List(items) => {
                items.iter().for_each(|item| self.expr(item));
            }
        }
    }

    fn named(&self) -> impl Iterator<Item = LocalId> + '_ {
        self.counts.keys().copied()
    }
}

struct Walk<'a, 't, 'p> {
    flow: &'a Flow<'t, 'p>,
    owned: &'a [bool],
    moves: Moves,
}

impl Walk<'_, '_, '_> {
    fn block(&mut self, block: &Block, after: &Live) -> Live {
        let mut live = after.clone();
        for statement in self.flow.live(block).iter().rev() {
            live = self.statement(statement, &live);
        }
        live
    }

    fn statement(&mut self, statement: &Stmt, after: &Live) -> Live {
        match statement {
            Stmt::Let { local, value } => {
                let mut defined = after.clone();
                defined.remove(local);
                self.unit(&Mentions::of(value), &defined, None)
            }
            Stmt::Assign { target, value } if reassigns_itself(target, value) => after.clone(),
            Stmt::Assign { target, value } => self.assign(target, value, after),
            Stmt::Return { value, .. } => match value {
                Some(value) => self.unit(&Mentions::of(value), &Live::new(), None),
                None => Live::new(),
            },
            Stmt::Expr(expr) => self.unit(&Mentions::of(expr), after, None),
            Stmt::If {
                arms, otherwise, ..
            } => {
                let mut next = self.block(otherwise, after);
                for (condition, body) in arms.iter().rev() {
                    let mut branches = self.block(body, after);
                    branches.extend(next);
                    next = self.unit(&Mentions::of(condition), &branches, None);
                }
                next
            }
            Stmt::While { condition, body } => self.repeated(condition, body, after),
            Stmt::For { item, list, body } => {
                let looped = match self.flow.loop_body(*item, list, body) {
                    Some(body) => self.looped(*item, body, after),
                    None => after.clone(),
                };
                self.unit(&Mentions::of(list), &looped, None)
            }
            Stmt::Match { scrutinee, cases } => {
                let arms = self.arms(scrutinee, cases, after);
                self.unit(&Mentions::of(scrutinee), &arms, None)
            }
        }
    }

    fn assign(&mut self, target: &Place, value: &Expr, after: &Live) -> Live {
        let mut mentions = Mentions::of(value);
        let stored = (target.steps.is_empty() && self.owned[target.root.0]).then_some(target.root);
        if stored.is_none() {
            mentions.place(target);
        }
        let mut live = self.unit(&mentions, after, stored);
        live.insert(target.root);
        let back = stored.is_some_and(|root| {
            mentions
                .reads
                .iter()
                .any(|(read, local)| *local == root && self.moves.moves(read))
        });
        let key = std::ptr::from_ref(value);
        if back {
            self.moves.stored_back.insert(key);
        } else {
            self.moves.stored_back.remove(&key);
        }
        live
    }

    fn repeated(&mut self, condition: &Expr, body: &Block, after: &Live) -> Live {
        let mentions = Mentions::of(condition);
        let mut exits = if is_true(condition) {
            Live::new()
        } else {
            after.clone()
        };
        let mut carried = Carried::default();
        carried.expr(condition);
        carried.block(body);
        exits.extend(carried.across_passes());
        let head = self.unit(&mentions, &exits, None);
        self.block(body, &head);
        head
    }

    fn looped(&mut self, item: LocalId, body: &Block, after: &Live) -> Live {
        let mut carried = Carried::default();
        carried.bound.insert(item);
        carried.block(body);
        let mut head = after.clone();
        head.extend(carried.across_passes());
        self.block(body, &head);
        head
    }

    fn arms(&mut self, scrutinee: &Expr, cases: &[Case], after: &Live) -> Live {
        if self.flow.diverges(scrutinee) {
            return after.clone();
        }
        let mut live = Live::new();
        for case in self.flow.reachable(scrutinee, cases) {
            if self.flow.never_bound(&case.pattern).is_some() {
                continue;
            }
            let mut entered = self.block(&case.body, after);
            for bound in binds(&case.pattern) {
                entered.remove(&bound);
            }
            live.extend(entered);
        }
        live
    }

    fn unit(&mut self, mentions: &Mentions, after: &Live, stored: Option<LocalId>) -> Live {
        for (read, local) in &mentions.reads {
            let key = std::ptr::from_ref(*read);
            if self.movable(read, *local, mentions, after, stored) {
                self.moves.moved.insert(key);
            } else {
                self.moves.moved.remove(&key);
            }
        }
        let mut live = after.clone();
        live.extend(mentions.named());
        live
    }

    fn movable(
        &self,
        read: &Expr,
        local: LocalId,
        mentions: &Mentions,
        after: &Live,
        stored: Option<LocalId>,
    ) -> bool {
        let needed_after = after.contains(&local);
        let wanted_after = stored == Some(local);
        self.owned[local.0]
            && !Types::is_copy(self.flow.ty(read))
            && self.flow.widened(read).is_none()
            && mentions.counts.get(&local) == Some(&1)
            && needed_after == wanted_after
    }
}

impl<'e> Mentions<'e> {
    fn of(expr: &'e Expr) -> Mentions<'e> {
        let mut mentions = Mentions::default();
        mentions.expr(expr);
        mentions
    }
}

fn binds(pattern: &Pattern) -> Vec<LocalId> {
    match pattern {
        Pattern::Wrapped { bind, .. } => bind.iter().copied().collect(),
        Pattern::Variant { binds, .. } => binds.iter().flatten().copied().collect(),
        Pattern::Wildcard | Pattern::Literal(_) | Pattern::None => Vec::new(),
    }
}

#[derive(Default)]
struct Carried {
    named: Live,
    bound: Live,
}

impl Carried {
    fn across_passes(&self) -> impl Iterator<Item = LocalId> + '_ {
        self.named.difference(&self.bound).copied()
    }

    fn expr(&mut self, expr: &Expr) {
        self.named.extend(Mentions::of(expr).named());
    }

    fn block(&mut self, block: &Block) {
        for statement in block {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &Stmt) {
        match statement {
            Stmt::Let { local, value } => {
                self.bound.insert(*local);
                self.expr(value);
            }
            Stmt::Assign { target, value } if reassigns_itself(target, value) => {}
            Stmt::Assign { target, value } => {
                let mut mentions = Mentions::of(value);
                mentions.place(target);
                self.named.extend(mentions.named());
            }
            Stmt::Return { value, .. } => value.iter().for_each(|value| self.expr(value)),
            Stmt::Expr(expr) => self.expr(expr),
            Stmt::If {
                arms, otherwise, ..
            } => {
                for (condition, body) in arms {
                    self.expr(condition);
                    self.block(body);
                }
                self.block(otherwise);
            }
            Stmt::While { condition, body } => {
                self.expr(condition);
                self.block(body);
            }
            Stmt::For { item, list, body } => {
                self.bound.insert(*item);
                self.expr(list);
                self.block(body);
            }
            Stmt::Match { scrutinee, cases } => {
                self.expr(scrutinee);
                for case in cases {
                    self.bound.extend(binds(&case.pattern));
                    self.block(&case.body);
                }
            }
        }
    }
}
