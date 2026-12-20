use pappaya_syntax::ast::{
    Arith, BinOp, Compare, Equality, Expr, ExprKind, Ident, Lit, Pattern, Stmt, StmtKind, TypeExpr,
    Wrapper,
};

use super::tree::{call_of, is_name};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Run {
    Counting,
    Number,
    Add,
}

pub(super) struct Local<'a> {
    pub(super) mutable: bool,
    pub(super) name: &'a Ident,
    pub(super) ty: Option<&'a TypeExpr>,
    pub(super) value: &'a Expr,
}

pub(super) enum Found<'a> {
    Counting {
        k: u128,
        item: &'a str,
        from: &'a Expr,
        to: &'a Expr,
        steps: &'a [Stmt],
    },
    Number {
        k: u128,
        text: &'a Expr,
        fallback: &'a Expr,
        local: Local<'a>,
    },
    Add {
        k: u128,
        value: &'a Expr,
        place: &'a Expr,
    },
}

impl Run {
    pub(super) const ALL: [Run; 3] = [Run::Counting, Run::Number, Run::Add];

    pub(super) fn size(self) -> usize {
        match self {
            Run::Counting => 4,
            Run::Number => 3,
            Run::Add => 2,
        }
    }

    pub(super) fn hidden(self) -> &'static [(&'static str, usize)] {
        match self {
            Run::Counting => &[("next", 6), ("last", 3), ("going", 3)],
            Run::Number => &[("number", 4), ("found", 2)],
            Run::Add => &[("add", 2)],
        }
    }

    pub(super) fn find(self, block: &[Stmt], at: usize) -> Option<Found<'_>> {
        let stmts = block.get(at..at + self.size())?;
        match self {
            Run::Counting => counting(stmts),
            Run::Number => number(stmts),
            Run::Add => add(stmts),
        }
    }
}

impl Found<'_> {
    pub(super) fn k(&self) -> u128 {
        match self {
            Found::Counting { k, .. } | Found::Number { k, .. } | Found::Add { k, .. } => *k,
        }
    }
}

pub(super) fn local(stmt: &Stmt) -> Option<Local<'_>> {
    match &stmt.kind {
        StmtKind::Let {
            mutable,
            name,
            ty,
            value,
            ..
        } => Some(Local {
            mutable: *mutable,
            name,
            ty: ty.as_ref(),
            value,
        }),
        _ => None,
    }
}

fn untyped(stmt: &Stmt, mutable: bool) -> Option<Local<'_>> {
    local(stmt).filter(|found| found.mutable == mutable && found.ty.is_none())
}

fn numbered<'n>(name: &'n str, stem: &str) -> Option<&'n str> {
    let k = name.strip_prefix(stem)?.strip_prefix('_')?;
    (!k.is_empty() && k.chars().all(|c| c.is_ascii_digit())).then_some(k)
}

fn binary(expr: &Expr, wanted: BinOp) -> Option<(&Expr, &Expr)> {
    match &expr.kind {
        ExprKind::Binary { op, left, right } if *op == wanted => Some((left, right)),
        _ => None,
    }
}

fn names_pair(expr: &Expr, op: BinOp, left: &str, right: &str) -> bool {
    binary(expr, op).is_some_and(|(l, r)| is_name(l, left) && is_name(r, right))
}

fn assigns<'s>(stmts: &'s [Stmt], target: &str) -> Option<&'s Expr> {
    match stmts {
        [stmt] => match &stmt.kind {
            StmtKind::Assign {
                target: place,
                value,
            } if is_name(place, target) => Some(value),
            _ => None,
        },
        _ => None,
    }
}

fn counting(stmts: &[Stmt]) -> Option<Found<'_>> {
    let [first, second, third, looped] = stmts else {
        return None;
    };
    let start = untyped(first, true)?;
    let k = numbered(&start.name.text, "next")?;
    let next = format!("next_{k}");
    let last = format!("last_{k}");
    let going = format!("going_{k}");
    let end = untyped(second, false).filter(|found| found.name.text == last)?;
    let flag = untyped(third, true).filter(|found| found.name.text == going)?;
    if !names_pair(flag.value, BinOp::Compare(Compare::Le), &next, &last) {
        return None;
    }
    let StmtKind::While { cond, body } = &looped.kind else {
        return None;
    };
    let steps = body.stmts.as_slice();
    if !is_name(cond, &going) || steps.len() < 2 {
        return None;
    }
    let item = untyped(&steps[0], false).filter(|found| is_name(found.value, &next))?;
    if !ends_counting(&steps[steps.len() - 1], &next, &last, &going) {
        return None;
    }
    Some(Found::Counting {
        k: k.parse().ok()?,
        item: &item.name.text,
        from: start.value,
        to: end.value,
        steps: &steps[1..steps.len() - 1],
    })
}

fn ends_counting(stmt: &Stmt, next: &str, last: &str, going: &str) -> bool {
    let StmtKind::If {
        arms,
        otherwise: Some(otherwise),
    } = &stmt.kind
    else {
        return false;
    };
    let [(cond, then)] = arms.as_slice() else {
        return false;
    };
    let stops = assigns(&then.stmts, going)
        .is_some_and(|value| matches!(value.kind, ExprKind::Lit(Lit::Bool(false))));
    let steps_on = assigns(&otherwise.stmts, next).is_some_and(|value| {
        binary(value, BinOp::Arith(Arith::Add))
            .is_some_and(|(l, r)| is_name(l, next) && matches!(r.kind, ExprKind::Lit(Lit::Int(1))))
    });
    names_pair(cond, BinOp::Equality(Equality::Eq), next, last) && stops && steps_on
}

fn number(stmts: &[Stmt]) -> Option<Found<'_>> {
    let [first, matched, last] = stmts else {
        return None;
    };
    let start = untyped(first, true)
        .filter(|found| matches!(found.value.kind, ExprKind::Lit(Lit::Int(0))))?;
    let k = numbered(&start.name.text, "number")?;
    let number = format!("number_{k}");
    let found = format!("found_{k}");
    let StmtKind::Match { scrutinee, cases } = &matched.kind else {
        return None;
    };
    let (callee, args) = call_of(scrutinee)?;
    let ([some, none], "parse_int") = (cases.as_slice(), callee) else {
        return None;
    };
    let binds_found = matches!(&some.pattern, Pattern::Wrapped { wrapper: Wrapper::Some, bind: Some(bind), .. } if bind.text == found);
    if !binds_found || !matches!(none.pattern, Pattern::None(_)) {
        return None;
    }
    assigns(&some.body.stmts, &number).filter(|value| is_name(value, &found))?;
    let fallback = assigns(&none.body.stmts, &number)?;
    let local = local(last).filter(|found| is_name(found.value, &number))?;
    Some(Found::Number {
        k: k.parse().ok()?,
        text: args.first().copied()?,
        fallback,
        local,
    })
}

fn add(stmts: &[Stmt]) -> Option<Found<'_>> {
    let [first, pushed] = stmts else {
        return None;
    };
    let made = untyped(first, false)?;
    let k = numbered(&made.name.text, "add")?;
    let StmtKind::Expr(call) = &pushed.kind else {
        return None;
    };
    let (callee, args) = call_of(call)?;
    let ("push", [place, value, ..]) = (callee, args.as_slice()) else {
        return None;
    };
    if !is_name(value, &format!("add_{k}")) {
        return None;
    }
    Some(Found::Add {
        k: k.parse().ok()?,
        value: made.value,
        place,
    })
}
