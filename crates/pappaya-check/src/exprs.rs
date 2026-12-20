use std::collections::HashSet;

use pappaya_diag::{Code, Span};
use pappaya_syntax::ast::{Arg, Arith, BinOp, Expr, ExprKind, Ident, Mode, UnOp, Wrapper};
use pappaya_syntax::deep;

use crate::body::Checker;
use crate::builtins::{Builtin, Returns, Slot, Target, builtin};
use crate::expected::Expected;
use crate::rejected::{Lowered, Rejected, both};
use crate::resolved::{self, Callee, FloatArith, Handle, Number, Operation, Ordered};
use crate::types::Ty;

pub(crate) struct Typed {
    pub(crate) ty: Ty,
    pub(crate) expr: Lowered<resolved::Expr>,
}

type Found = (Ty, Lowered<resolved::ExprKind>);

fn rejected(rejection: Rejected) -> Found {
    (Ty::Unknown, Err(rejection))
}

fn boxed(expr: resolved::Expr) -> Box<resolved::Expr> {
    Box::new(expr)
}

fn binary_kind(
    operation: Operation,
    left: Lowered<resolved::Expr>,
    right: Lowered<resolved::Expr>,
) -> Lowered<resolved::ExprKind> {
    let (left, right) = both(left, right)?;
    Ok(resolved::ExprKind::Binary {
        operation,
        left: boxed(left),
        right: boxed(right),
    })
}

fn ordered(ty: &Ty) -> Option<Ordered> {
    match ty {
        Ty::Int => Some(Ordered::Int),
        Ty::Float => Some(Ordered::Float),
        Ty::Str => Some(Ordered::Str),
        _ => None,
    }
}

fn operation(op: BinOp, operands: &Ty) -> Option<Operation> {
    match (op, operands) {
        (BinOp::Logic(logic), _) => Some(Operation::Logic(logic)),
        (BinOp::Equality(equality), _) => Some(Operation::Equality(equality)),
        (BinOp::Compare(compare), operands) => {
            ordered(operands).map(|ordered| Operation::Compare(compare, ordered))
        }
        (BinOp::Arith(arith), Ty::Int) => Some(Operation::IntArith(arith)),
        (BinOp::Arith(arith), Ty::Float) => FloatArith::of(arith).map(Operation::FloatArith),
        (BinOp::Arith(Arith::Add), Ty::Str) => Some(Operation::Concat),
        (BinOp::Arith(_), _) => None,
    }
}

pub(crate) enum Draft {
    Ready(Lowered<resolved::Expr>),
    Pending { found: Ty, step: Step, span: Span },
}

pub(crate) enum Step {
    Negate {
        operand: Box<Draft>,
        operand_span: Span,
    },
    Arith {
        arith: Arith,
        left: Box<Draft>,
        right: Box<Draft>,
    },
    Wrapped {
        wrapper: Wrapper,
        value: Box<Draft>,
    },
    List {
        items: Vec<Draft>,
    },
    Try {
        inner: Box<Draft>,
        err: Ty,
    },
    Index {
        list: Box<Draft>,
        index: Lowered<resolved::Expr>,
    },
    Get {
        target: resolved::Builtin,
        args: Vec<(Mode, Draft, Span)>,
    },
}

fn ready(ty: &Ty, kind: Lowered<resolved::ExprKind>, span: Span) -> Draft {
    Draft::Ready(kind.map(|kind| resolved::Expr {
        kind,
        span,
        ty: ty.clone(),
    }))
}

fn pending(found: &Ty, step: Step, span: Span) -> Draft {
    Draft::Pending {
        found: found.clone(),
        step,
        span,
    }
}

fn names_its_own_need(found: &Ty, expected: Expected<'_>, draft: &Draft) -> bool {
    matches!(expected, Expected::Free)
        && *found == Ty::Hole
        && matches!(
            draft,
            Draft::Pending {
                step: Step::Negate { .. } | Step::Arith { .. },
                ..
            }
        )
}

fn accepts(draft: &Draft, given: &Ty) -> bool {
    let Draft::Pending { found, step, .. } = draft else {
        return true;
    };
    let ty = &found.fill(given);
    match step {
        Step::Negate { operand, .. } => {
            matches!(ty, Ty::Int | Ty::Float | Ty::Hole | Ty::Unknown) && accepts(operand, ty)
        }
        Step::Arith { arith, left, right } => {
            (ty.is_unknown() || operation(BinOp::Arith(*arith), ty).is_some())
                && accepts(left, ty)
                && accepts(right, ty)
        }
        Step::Wrapped { wrapper, value } => {
            let carried = match (wrapper, ty) {
                (Wrapper::Some, Ty::Option(value)) => value.as_ref(),
                (Wrapper::Ok, Ty::Result(ok, _)) => ok.as_ref(),
                (Wrapper::Err, Ty::Result(_, err)) => err.as_ref(),
                _ => &Ty::Unknown,
            };
            accepts(value, carried)
        }
        Step::List { items } => {
            let item = match ty {
                Ty::List(item) => item.as_ref(),
                _ => &Ty::Unknown,
            };
            items.iter().all(|value| accepts(value, item))
        }
        Step::Try { inner, err } => accepts(inner, &Ty::result(ty.clone(), err.clone())),
        Step::Index { list, .. } => accepts(list, &Ty::list(ty.clone())),
        Step::Get { args, .. } => {
            let list = match ty {
                Ty::Option(item) => Ty::list(item.as_ref().clone()),
                _ => Ty::Unknown,
            };
            args.iter().all(|(_, value, _)| accepts(value, &list))
        }
    }
}

fn without_holes(ty: Option<Ty>) -> Ty {
    ty.map_or(Ty::Unknown, |ty| ty.with_holes_as(&Ty::Unknown))
}

fn found_operands(left: &Ty, right: &Ty) -> String {
    match (left, right) {
        (open, known) | (known, open) if open.is_unknown() => known.to_string(),
        (left, right) => format!("{left} and {right}"),
    }
}

fn numeric(expected: Expected<'_>) -> Expected<'_> {
    match expected.ty() {
        Some(Ty::Int | Ty::Float | Ty::Str) => expected,
        _ => Expected::Deferred,
    }
}

fn needs(op: BinOp) -> &'static str {
    match op {
        BinOp::Arith(Arith::Rem) => "two Ints",
        BinOp::Arith(Arith::Add) | BinOp::Compare(_) => "two Ints, two Floats or two Strings",
        BinOp::Arith(Arith::Sub | Arith::Mul | Arith::Div) => "two Ints or two Floats",
        BinOp::Equality(_) | BinOp::Logic(_) => "two values of the same type",
    }
}

impl Checker<'_> {
    pub(crate) fn check_expr(&mut self, expr: &Expr, expected: Expected<'_>) -> Typed {
        let (ty, draft) = self.settle(expr, expected);
        self.fitted(ty, draft, expected, expr.span)
    }

    pub(crate) fn check_argument(&mut self, value: &Expr, expected: Expected<'_>) -> Typed {
        if let Some(Ty::Handle(handle)) = expected.ty()
            && let Some(unnamed) = self.unnamed_handle(value, handle.name())
        {
            return unnamed;
        }
        let (ty, draft) = self.settle_argument(value, expected);
        self.fitted(ty, draft, expected, value.span)
    }

    fn infer_argument(&mut self, value: &Expr, expected: Expected<'_>) -> Typed {
        let (ty, draft) = self.settle_argument(value, expected);
        let expr = self.lower(draft, &ty);
        Typed { ty, expr }
    }

    fn settle_argument(&mut self, value: &Expr, expected: Expected<'_>) -> (Ty, Draft) {
        match &value.kind {
            ExprKind::Name(name) => {
                let (ty, kind) = self.named(name);
                (ty.clone(), ready(&ty, kind, value.span))
            }
            _ => self.settle(value, expected),
        }
    }

    fn unnamed_handle(&mut self, value: &Expr, wanted: &str) -> Option<Typed> {
        if matches!(value.kind, ExprKind::Name(_) | ExprKind::Constant(_)) {
            return None;
        }
        let unnamed = self.error(
            Code::HandleMisused,
            value.span,
            format!("a {wanted} argument must be the name of a handle parameter"),
        );
        Some(Typed {
            ty: Ty::Unknown,
            expr: Err(unnamed),
        })
    }

    fn fitted(&mut self, ty: Ty, draft: Draft, expected: Expected<'_>, span: Span) -> Typed {
        match expected.ty() {
            Some(wanted) if !ty.fits(wanted) => {
                let mismatch = self.error(
                    Code::TypeMismatch,
                    span,
                    format!("expected {wanted}, found {ty}"),
                );
                Typed {
                    ty: Ty::Unknown,
                    expr: self.refused(draft, mismatch),
                }
            }
            _ => {
                let expr = self.lower(draft, &ty);
                Typed { ty, expr }
            }
        }
    }

    fn refused(&mut self, draft: Draft, refusal: Rejected) -> Lowered<resolved::Expr> {
        self.lower(draft, &Ty::Unknown).and(Err(refusal))
    }

    pub(crate) fn infer_unwanted(&mut self, expr: &Expr) {
        self.while_unwanted(|checker| {
            let (_, draft) = checker.settle(expr, Expected::Deferred);
            let _ = checker.lower(draft, &Ty::Unknown);
        });
    }

    fn infer_unwanted_argument(&mut self, value: &Expr) {
        self.while_unwanted(|checker| {
            let (_, draft) = checker.settle_argument(value, Expected::Deferred);
            let _ = checker.lower(draft, &Ty::Unknown);
        });
    }

    pub(crate) fn infer(&mut self, expr: &Expr, expected: Expected<'_>) -> Typed {
        let (ty, draft) = self.settle(expr, expected);
        let expr = self.lower(draft, &ty);
        Typed { ty, expr }
    }

    fn settle(&mut self, expr: &Expr, expected: Expected<'_>) -> (Ty, Draft) {
        let (found, draft) = self.draft(expr, expected);
        if names_its_own_need(&found, expected, &draft) {
            let lowered = self.lower(draft, &found);
            return (Ty::Unknown, Draft::Ready(lowered));
        }
        let ty = self.settled(found, expected, expr.span);
        if accepts(&draft, &ty) {
            return (ty, draft);
        }
        let lowered = self.lower(draft, &ty);
        (Ty::Unknown, Draft::Ready(lowered))
    }

    fn draft(&mut self, expr: &Expr, expected: Expected<'_>) -> (Ty, Draft) {
        match deep(|| self.draft_kind(expr, expected)) {
            (_, rejected @ Draft::Ready(Err(_))) => (Ty::Unknown, rejected),
            drafted => drafted,
        }
    }

    fn settled(&mut self, found: Ty, expected: Expected<'_>, span: Span) -> Ty {
        match expected {
            Expected::Type(wanted) => found.fill(wanted.ty()),
            Expected::Deferred => found,
            Expected::Free if found.has_failed_part() => Ty::Unknown,
            Expected::Free if found.has_holes() => {
                let example = found.with_holes_as(&Ty::Int).to_string();
                self.cannot_infer(span, "this value", &example)
            }
            Expected::Free => found,
        }
    }

    fn draft_kind(&mut self, expr: &Expr, expected: Expected<'_>) -> (Ty, Draft) {
        let span = expr.span;
        let (ty, kind) = match &expr.kind {
            ExprKind::Unary {
                op: UnOp::Neg,
                operand,
            } => return self.negate(operand, expected, span),
            ExprKind::Binary {
                op: BinOp::Arith(arith),
                left,
                right,
            } => return self.arithmetic(*arith, left, right, expected, span),
            ExprKind::Index { base, index } => return self.index(base, index, expected, span),
            ExprKind::Try(inner) => return self.try_operator(inner, expected, span),
            ExprKind::Wrapped { wrapper, value } => {
                return self.wrapped(*wrapper, value, expected, span);
            }
            ExprKind::List(items) => return self.list(items, expected, span),
            ExprKind::Lit(literal) => (
                Ty::of_literal(literal),
                Ok(resolved::ExprKind::Literal(literal.clone())),
            ),
            ExprKind::Name(name) => self.local(name),
            ExprKind::Constant(name) => self.constant(name),
            ExprKind::Unary {
                op: UnOp::Not,
                operand,
            } => self.not(operand),
            ExprKind::Binary { op, left, right } => {
                return self.compared(*op, left, right, span);
            }
            ExprKind::Call { callee, args } => {
                return self
                    .explaining_inference(|checker| checker.call(callee, args, expected, span));
            }
            ExprKind::Field { base, name } => self.field(base, name),
            ExprKind::Record { name, fields } => {
                self.explaining_inference(|checker| checker.record(name, fields, span))
            }
            ExprKind::None => (
                Ty::option(Self::hinted_value(expected)),
                Ok(resolved::ExprKind::None),
            ),
            ExprKind::Variant {
                choice,
                option,
                args,
            } => self
                .explaining_inference(|checker| checker.choice_option(choice, option, args, span)),
        };
        (ty.clone(), ready(&ty, kind, span))
    }

    fn hinted_value(expected: Expected<'_>) -> Ty {
        match expected.ty() {
            Some(Ty::Option(value)) => value.as_ref().clone(),
            _ => Ty::Hole,
        }
    }

    fn function_err(&self) -> Ty {
        match &self.ret {
            Ty::Result(_, err) => err.as_ref().clone(),
            Ty::Unknown => Ty::Unknown,
            _ => Ty::Hole,
        }
    }

    fn outside_result(&self) -> Option<String> {
        match &self.ret {
            Ty::Result(..) | Ty::Unknown => None,
            other => Some(format!(
                "`?` can only be used in a function that returns a Result, and this one returns {other}"
            )),
        }
    }

    fn lower_all(&mut self, drafts: Vec<Draft>, ty: &Ty) -> Vec<Lowered<resolved::Expr>> {
        let (refused, rest): (Vec<_>, Vec<_>) = drafts
            .into_iter()
            .enumerate()
            .partition(|(_, draft)| !accepts(draft, ty));
        let mut lowered: Vec<(usize, Lowered<resolved::Expr>)> = refused
            .into_iter()
            .chain(rest)
            .map(|(at, draft)| (at, self.lower(draft, ty)))
            .collect();
        lowered.sort_by_key(|(at, _)| *at);
        lowered.into_iter().map(|(_, value)| value).collect()
    }

    fn lower_pair(
        &mut self,
        left: Draft,
        right: Draft,
        ty: &Ty,
    ) -> (Lowered<resolved::Expr>, Lowered<resolved::Expr>) {
        if accepts(&right, ty) || !accepts(&left, ty) {
            let left = self.lower(left, ty);
            (left, self.lower(right, ty))
        } else {
            let right = self.lower(right, ty);
            (self.lower(left, ty), right)
        }
    }

    fn abandoned(&mut self, drafts: Vec<Draft>, ty: &Ty, span: Span) -> Draft {
        let lowered = self.lower_all(drafts, ty);
        let rejection = match lowered.into_iter().collect::<Lowered<Vec<_>>>() {
            Err(rejection) => rejection,
            Ok(_) => self.failed_already(span),
        };
        Draft::Ready(Err(rejection))
    }

    fn try_operator(&mut self, inner: &Expr, expected: Expected<'_>, span: Span) -> (Ty, Draft) {
        let context = Ty::result(
            expected.ty().cloned().unwrap_or(Ty::Hole),
            self.function_err(),
        );
        let (found, inner) = self.draft(inner, Expected::of(&context));
        let (ok, err) = match &found {
            Ty::Result(ok, err) => (ok.as_ref().clone(), err.as_ref().clone()),
            Ty::Unknown => {
                if let Some(message) = self.outside_result() {
                    self.error(Code::MisplacedTry, span, message);
                }
                return (
                    Ty::Unknown,
                    pending(
                        &found,
                        Step::Try {
                            inner: Box::new(inner),
                            err: self.function_err(),
                        },
                        span,
                    ),
                );
            }
            other => {
                self.error(
                    Code::MisplacedTry,
                    span,
                    format!("`?` works only on a Result, found {other}"),
                );
                return (Ty::Unknown, self.abandoned(vec![inner], &Ty::Unknown, span));
            }
        };
        let misplaced = match &self.ret {
            Ty::Result(_, function_err) if err.fits(function_err) => None,
            Ty::Result(_, function_err) => Some(format!(
                "`?` would return Err({err}), but this function's error type is {function_err}; match on the Result and convert the error"
            )),
            _ => self.outside_result(),
        };
        match misplaced {
            Some(message) => {
                self.error(Code::MisplacedTry, span, message);
                (Ty::Unknown, self.abandoned(vec![inner], &Ty::Unknown, span))
            }
            None => (
                ok.clone(),
                pending(
                    &ok,
                    Step::Try {
                        inner: Box::new(inner),
                        err: self.function_err(),
                    },
                    span,
                ),
            ),
        }
    }

    fn local(&mut self, name: &Ident) -> Found {
        let found = self.named(name);
        match found.0 {
            Ty::Handle(handle) => rejected(self.error(
                Code::HandleMisused,
                name.span,
                format!(
                    "`{}` is a {} handle; a handle can only be passed as an argument to a function",
                    name.text,
                    handle.name()
                ),
            )),
            _ => found,
        }
    }

    fn named(&mut self, name: &Ident) -> Found {
        let Some(local) = self.locals.lookup(&name.text) else {
            return self.unknown_name("name", name);
        };
        let (ty, slot, given_away) = (local.ty.clone(), local.slot, local.sunk_at.is_some());
        if given_away {
            return rejected(self.error(
                Code::UseAfterSink,
                name.span,
                format!(
                    "`{}` was given away with `sink`; assign it a new value before using it again",
                    name.text
                ),
            ));
        }
        (ty, Ok(resolved::ExprKind::Local(slot)))
    }

    fn constant(&mut self, name: &Ident) -> Found {
        match self.globals.constants.get(&name.text) {
            Some(constant) => (
                constant.ty.clone(),
                constant.value.clone().map(resolved::ExprKind::Literal),
            ),
            None => self.unknown_name("constant", name),
        }
    }

    fn unknown_name(&mut self, what: &str, name: &Ident) -> Found {
        rejected(self.error(
            Code::UnknownName,
            name.span,
            format!("unknown {what} `{}`", name.text),
        ))
    }

    fn not(&mut self, operand: &Expr) -> Found {
        let found = self.check_expr(operand, Expected::of(&Ty::Bool));
        let ty = if found.ty.has_failed_part() {
            Ty::Unknown
        } else {
            Ty::Bool
        };
        (
            ty,
            found
                .expr
                .map(|inner| resolved::ExprKind::Not(boxed(inner))),
        )
    }

    fn negate(&mut self, operand: &Expr, expected: Expected<'_>, span: Span) -> (Ty, Draft) {
        let hint = match expected.ty() {
            Some(Ty::Int | Ty::Float) => expected,
            _ => Expected::Deferred,
        };
        let (found, inner) = self.draft(operand, hint);
        let ty = match found {
            Ty::Int | Ty::Float | Ty::Hole => found,
            failed if failed.has_failed_part() => Ty::Unknown,
            other => {
                self.error(
                    Code::TypeMismatch,
                    operand.span,
                    format!("`-` needs an Int or a Float, found {other}"),
                );
                return (Ty::Unknown, self.abandoned(vec![inner], &Ty::Unknown, span));
            }
        };
        let step = Step::Negate {
            operand: Box::new(inner),
            operand_span: operand.span,
        };
        (ty.clone(), pending(&ty, step, span))
    }

    fn arithmetic(
        &mut self,
        arith: Arith,
        left: &Expr,
        right: &Expr,
        expected: Expected<'_>,
        span: Span,
    ) -> (Ty, Draft) {
        let op = BinOp::Arith(arith);
        let hint = numeric(expected);
        let (left_ty, left) = self.draft(left, hint);
        let (right_ty, right) = self.draft(right, hint);
        let failed = Ty::any_failed([&left_ty, &right_ty]);
        let ty = match Ty::merged([&left_ty, &right_ty]) {
            Some(merged) if failed && (merged == Ty::Hole || operation(op, &merged).is_some()) => {
                let survivors = without_holes(Some(merged));
                return (
                    Ty::Unknown,
                    self.abandoned(vec![left, right], &survivors, span),
                );
            }
            Some(Ty::Hole) => Ty::Hole,
            Some(merged) if operation(op, &merged).is_some() => {
                if !accepts(&left, &merged) || !accepts(&right, &merged) {
                    let operands = without_holes(Some(merged));
                    return (
                        Ty::Unknown,
                        self.abandoned(vec![left, right], &operands, span),
                    );
                }
                merged
            }
            _ => {
                self.error(
                    Code::TypeMismatch,
                    span,
                    format!(
                        "`{}` needs {}, found {}",
                        op.symbol(),
                        needs(op),
                        found_operands(&left_ty, &right_ty)
                    ),
                );
                return (
                    Ty::Unknown,
                    self.abandoned(vec![left, right], &Ty::Unknown, span),
                );
            }
        };
        let step = Step::Arith {
            arith,
            left: Box::new(left),
            right: Box::new(right),
        };
        (ty.clone(), pending(&ty, step, span))
    }

    fn compared(&mut self, op: BinOp, left: &Expr, right: &Expr, span: Span) -> (Ty, Draft) {
        if let BinOp::Logic(logic) = op {
            let left = self.check_expr(left, Expected::of(&Ty::Bool));
            let right = self.check_expr(right, Expected::of(&Ty::Bool));
            let ty = if left.ty.has_failed_part() || right.ty.has_failed_part() {
                Ty::Unknown
            } else {
                Ty::Bool
            };
            let kind = binary_kind(Operation::Logic(logic), left.expr, right.expr);
            return (ty.clone(), ready(&ty, kind, span));
        }
        let left_span = left.span;
        let (left_ty, left) = self.draft(left, Expected::Deferred);
        let (right_ty, right) = self.draft(right, Expected::Deferred);
        let failed = Ty::any_failed([&left_ty, &right_ty]);
        let merged = Ty::merged([&left_ty, &right_ty]);
        let unordered = matches!(op, BinOp::Compare(_))
            && merged
                .as_ref()
                .is_some_and(|merged| *merged != Ty::Hole && ordered(merged).is_none());
        if merged.is_none() || unordered {
            self.error(
                Code::TypeMismatch,
                span,
                format!(
                    "`{}` needs {}, found {}",
                    op.symbol(),
                    needs(op),
                    found_operands(&left_ty, &right_ty)
                ),
            );
            return (
                Ty::Unknown,
                self.abandoned(vec![left, right], &Ty::Unknown, span),
            );
        }
        let operands = without_holes(merged.clone());
        if failed {
            return (
                Ty::Unknown,
                self.abandoned(vec![left, right], &operands, span),
            );
        }
        let refused = !accepts(&left, &operands) || !accepts(&right, &operands);
        if refused {
            return (
                Ty::Unknown,
                self.abandoned(vec![left, right], &operands, span),
            );
        }
        if let Some(open) = merged.filter(Ty::has_holes) {
            let example = open.with_holes_as(&Ty::Int).to_string();
            self.unresolved(&open, left_span, "this value", Some(&example));
            return (
                Ty::Unknown,
                self.abandoned(vec![left, right], &operands, span),
            );
        }
        let Some(operation) = operation(op, &operands) else {
            return (
                Ty::Unknown,
                self.abandoned(vec![left, right], &operands, span),
            );
        };
        let (left, right) = self.lower_pair(left, right, &operands);
        (
            Ty::Bool,
            ready(&Ty::Bool, binary_kind(operation, left, right), span),
        )
    }

    fn failed_already(&mut self, span: Span) -> crate::rejected::Rejected {
        self.unresolved(&Ty::Unknown, span, "this value", None)
    }

    fn lower(&mut self, draft: Draft, ty: &Ty) -> Lowered<resolved::Expr> {
        deep(|| self.lower_kind(draft, ty))
    }

    fn lower_kind(&mut self, draft: Draft, given: &Ty) -> Lowered<resolved::Expr> {
        let (found, step, span) = match draft {
            Draft::Ready(lowered) => {
                return lowered.map(|expr| resolved::Expr {
                    ty: expr.ty.fill(given),
                    ..expr
                });
            }
            Draft::Pending { found, step, span } => (found, step, span),
        };
        let ty = &found.fill(given);
        let kind = match step {
            Step::Negate {
                operand,
                operand_span,
            } => {
                let number = self.number(ty, operand_span);
                let operand_ty = if number.is_ok() { ty } else { &Ty::Unknown };
                let operand = self.lower(*operand, operand_ty);
                both(number, operand)
                    .map(|(number, operand)| resolved::ExprKind::Negate(number, boxed(operand)))
            }
            Step::Arith { arith, left, right } => {
                let operation = self.arithmetic_operation(arith, ty, span);
                let operands_ty = if operation.is_ok() { ty } else { &Ty::Unknown };
                let (left, right) = self.lower_pair(*left, *right, operands_ty);
                operation.and_then(|operation| binary_kind(operation, left, right))
            }
            Step::Wrapped { wrapper, value } => {
                let carried = match (wrapper, ty) {
                    (Wrapper::Some, Ty::Option(value)) => value.as_ref().clone(),
                    (Wrapper::Ok, Ty::Result(ok, _)) => ok.as_ref().clone(),
                    (Wrapper::Err, Ty::Result(_, err)) => err.as_ref().clone(),
                    _ => Ty::Unknown,
                };
                let value = self.lower(*value, &carried);
                value.map(|value| resolved::ExprKind::Wrapped {
                    wrapper,
                    value: boxed(value),
                })
            }
            Step::List { items } => {
                let item = match ty {
                    Ty::List(item) => item.as_ref().clone(),
                    _ => Ty::Unknown,
                };
                let items: Lowered<Vec<resolved::Expr>> =
                    self.lower_all(items, &item).into_iter().collect();
                items.map(resolved::ExprKind::List)
            }
            Step::Try { inner, err } => {
                let context = Ty::result(ty.clone(), err);
                let inner = self.lower(*inner, &context);
                inner.map(|inner| resolved::ExprKind::Try(boxed(inner)))
            }
            Step::Index { list, index } => {
                let list = self.lower(*list, &Ty::list(ty.clone()));
                both(list, index).map(|(list, index)| resolved::ExprKind::Index {
                    list: boxed(list),
                    index: boxed(index),
                })
            }
            Step::Get { target, args } => {
                let list_span = args.first().map_or(span, |(_, _, list_span)| *list_span);
                let (list, open) = match ty {
                    Ty::Option(item) if item.has_holes() && !item.has_failed_part() => {
                        let open = Ty::list(item.as_ref().clone());
                        let settled = self.settled(open, Expected::Free, list_span);
                        (settled, Err(self.failed_already(list_span)))
                    }
                    Ty::Option(item) => (Ty::list(item.as_ref().clone()), Ok(())),
                    _ => (Ty::Unknown, Ok(())),
                };
                let (places, drafts): (Vec<(Mode, Span)>, Vec<Draft>) = args
                    .into_iter()
                    .map(|(mode, draft, span)| ((mode, span), draft))
                    .unzip();
                let values = self.lower_all(drafts, &list);
                let args: Vec<Lowered<resolved::Arg>> = places
                    .into_iter()
                    .zip(values)
                    .map(|((mode, span), value)| self.argument(mode, value, span))
                    .collect();
                let args: Lowered<Vec<resolved::Arg>> = args.into_iter().collect();
                both(open, args).map(|((), args)| resolved::ExprKind::Call {
                    callee: Callee::Builtin(target),
                    args,
                })
            }
        };
        kind.map(|kind| resolved::Expr {
            kind,
            span,
            ty: ty.clone(),
        })
    }

    fn number(&mut self, ty: &Ty, span: Span) -> Lowered<Number> {
        match ty {
            Ty::Int => Ok(Number::Int),
            Ty::Float => Ok(Number::Float),
            Ty::Unknown => Err(self.failed_already(span)),
            Ty::Hole => Err(self.unresolved(
                ty,
                span,
                "the operand of `-`, which needs an Int or a Float",
                Some("Int"),
            )),
            other => Err(self.error(
                Code::TypeMismatch,
                span,
                format!("`-` needs an Int or a Float, found {other}"),
            )),
        }
    }

    fn arithmetic_operation(&mut self, arith: Arith, ty: &Ty, span: Span) -> Lowered<Operation> {
        let op = BinOp::Arith(arith);
        match operation(op, ty) {
            Some(operation) => Ok(operation),
            None if *ty == Ty::Unknown => Err(self.failed_already(span)),
            None if *ty == Ty::Hole => Err(self.unresolved(
                ty,
                span,
                &format!(
                    "the operands of `{}`, which need {}",
                    op.symbol(),
                    needs(op)
                ),
                Some("Int"),
            )),
            None => Err(self.error(
                Code::TypeMismatch,
                span,
                format!("`{}` needs {}, found {ty}", op.symbol(), needs(op)),
            )),
        }
    }

    fn field(&mut self, record: &Expr, field: &Ident) -> Found {
        let base = self.infer(record, Expected::Free);
        let globals = self.globals;
        let (ty, position) = match &base.ty {
            Ty::Record(declared) => {
                let name = declared.name();
                match globals.record(declared).field(&field.text) {
                    Some((position, ty)) => (ty.clone(), Ok((declared.clone(), position))),
                    None => (
                        Ty::Unknown,
                        Err(self.error(
                            Code::UnknownField,
                            field.span,
                            format!("record `{name}` has no field `{}`", field.text),
                        )),
                    ),
                }
            }
            Ty::Unknown => {
                let what = format!("the value before `.{}`, which must be a record", field.text);
                (
                    Ty::Unknown,
                    Err(self.unresolved(&base.ty, field.span, &what, None)),
                )
            }
            other => (
                Ty::Unknown,
                Err(self.error(
                    Code::UnknownField,
                    field.span,
                    format!("{other} has no fields, so it has no `{}`", field.text),
                )),
            ),
        };
        let lowered = both(base.expr, position).map(|(record, (declared, field))| {
            resolved::ExprKind::Field {
                record: boxed(record),
                declared,
                field,
            }
        });
        (ty, lowered)
    }

    fn index(
        &mut self,
        list: &Expr,
        position: &Expr,
        expected: Expected<'_>,
        span: Span,
    ) -> (Ty, Draft) {
        let as_list = expected.ty().map(|item| Ty::list(item.clone()));
        let hint = as_list.as_ref().map_or(Expected::Deferred, Expected::of);
        let (list_ty, list_draft) = self.draft(list, hint);
        let list_ty = match list_ty {
            Ty::Hole => Ty::list(Ty::Hole),
            known => known,
        };
        let (position_ty, position_draft) = self.settle(position, Expected::of(&Ty::Int));
        let (ty, bad) = match list_ty {
            Ty::List(_) if position_ty.has_failed_part() => (Ty::Unknown, None),
            Ty::List(item) if position_ty.fits(&Ty::Int) => (*item, None),
            Ty::List(_) => {
                let bad = self.error(
                    Code::BadIndex,
                    position.span,
                    format!("a list index must be an Int, found {position_ty}"),
                );
                (Ty::Unknown, Some(bad))
            }
            failed if failed.has_failed_part() => (Ty::Unknown, None),
            other => {
                let bad = self.error(
                    Code::BadIndex,
                    list.span,
                    format!("only a List can be indexed, found {other}"),
                );
                (Ty::Unknown, Some(bad))
            }
        };
        let position_lowering = if position_ty.fits(&Ty::Int) {
            position_ty
        } else {
            Ty::Unknown
        };
        let index = self.lower(position_draft, &position_lowering);
        let step = Step::Index {
            list: Box::new(list_draft),
            index: bad.map_or(index, Err),
        };
        (ty.clone(), pending(&ty, step, span))
    }

    fn call(
        &mut self,
        callee: &Ident,
        args: &[Arg],
        expected: Expected<'_>,
        span: Span,
    ) -> (Ty, Draft) {
        let globals = self.globals;
        if let Some(sig) = globals.functions.get(&callee.text) {
            let arity = self.arity(&callee.text, sig.params.len(), args.len(), span);
            let modes: Vec<Mode> = sig.params.iter().map(|(mode, _)| *mode).collect();
            if let Err(refused) = both(arity, self.check_call_modes(&modes, args)) {
                for (index, arg) in args.iter().enumerate() {
                    self.infer_unwanted_argument(&arg.value);
                    if let Some((mode, _)) = sig.params.get(index) {
                        self.after_argument(arg, *mode);
                    }
                }
                return (Ty::Unknown, Draft::Ready(Err(refused)));
            }
            let mut lowered = Vec::with_capacity(args.len());
            for (arg, (mode, ty)) in args.iter().zip(&sig.params) {
                let value = self.check_argument(&arg.value, Expected::of(ty));
                lowered.push(self.argument(*mode, value.expr, arg.value.span));
                self.after_argument(arg, *mode);
            }
            let args: Lowered<Vec<resolved::Arg>> = lowered.into_iter().collect();
            let kind = args.map(|args| resolved::ExprKind::Call {
                callee: Callee::Function(sig.id),
                args,
            });
            return (sig.ret.clone(), ready(&sig.ret, kind, span));
        }
        if let Some(builtin) = builtin(&callee.text) {
            return self.builtin_call(builtin, args, expected, span);
        }
        let unknown = self.error(
            Code::UnknownFunction,
            callee.span,
            format!("unknown function `{}`", callee.text),
        );
        for arg in args {
            self.infer_unwanted_argument(&arg.value);
        }
        (Ty::Unknown, Draft::Ready(Err(unknown)))
    }

    fn arity(&mut self, name: &str, wanted: usize, found: usize, span: Span) -> Lowered<()> {
        if wanted == found {
            return Ok(());
        }
        Err(self.error(
            Code::WrongArgumentCount,
            span,
            format!("`{name}` takes {wanted} argument(s), found {found}"),
        ))
    }

    fn measured(&mut self, value: &Expr) -> (Typed, Lowered<resolved::Builtin>) {
        let found = self.infer_argument(value, Expected::Free);
        let target = match found.ty {
            Ty::Str => Ok(resolved::Builtin::TextLength),
            Ty::List(_) => Ok(resolved::Builtin::ListLength),
            Ty::Unknown => Err(self.unresolved(
                &found.ty,
                value.span,
                "the argument of `len`, which needs a String or a List",
                Some("String"),
            )),
            ref other => Err(self.error(
                Code::TypeMismatch,
                value.span,
                format!("expected a String or a List, found {other}"),
            )),
        };
        (found, target)
    }

    fn builtin_call(
        &mut self,
        builtin: &Builtin,
        args: &[Arg],
        expected: Expected<'_>,
        span: Span,
    ) -> (Ty, Draft) {
        let arity = self.arity(builtin.name, builtin.params.len(), args.len(), span);
        let modes: Vec<Mode> = builtin.params.iter().map(|(mode, _)| *mode).collect();
        if let Err(refused) = both(arity, self.check_call_modes(&modes, args)) {
            for arg in args {
                self.infer_unwanted_argument(&arg.value);
            }
            return (Ty::Unknown, Draft::Ready(Err(refused)));
        }
        let mut item: Option<Ty> = match (&builtin.returns, expected.ty()) {
            (Returns::OptionOfItem, Some(Ty::Option(value))) if !value.has_holes() => {
                Some(value.as_ref().clone())
            }
            _ => None,
        };
        let deferred =
            matches!(builtin.returns, Returns::OptionOfItem) && !matches!(expected, Expected::Free);
        let mut target = match builtin.target {
            Target::Always(target) => Some(Ok(target)),
            Target::LengthOfArgument => None,
        };
        let mut lowered = Vec::with_capacity(args.len());
        let mut waiting = false;
        let mut open_list = None;
        for (arg, (mode, slot)) in args.iter().zip(builtin.params) {
            let value = &arg.value;
            let checked = match slot {
                Slot::Int => self.check_argument(value, Expected::of(&Ty::Int)),
                Slot::Str => self.check_argument(value, Expected::of(&Ty::Str)),
                Slot::ListOfStr => self.check_argument(value, Expected::of(&Ty::list(Ty::Str))),
                Slot::Stdin => self.check_argument(value, Expected::of(&Ty::Handle(Handle::Stdin))),
                Slot::Fs => self.check_argument(value, Expected::of(&Ty::Handle(Handle::Fs))),
                Slot::Output => self.output(value),
                Slot::ListOfAny => {
                    let context = item.clone().map(Ty::list);
                    let wanted = context.as_ref().map_or(Expected::Deferred, Expected::of);
                    let free = context.is_none() && !deferred && *mode == Mode::Read;
                    let (found, draft) = match (wanted, &value.kind) {
                        (Expected::Deferred, kind)
                            if *mode == Mode::Read && !matches!(kind, ExprKind::Name(_)) =>
                        {
                            waiting = !free;
                            self.draft(value, wanted)
                        }
                        _ => {
                            let found = self.infer_argument(value, wanted);
                            (found.ty, Draft::Ready(found.expr))
                        }
                    };
                    if free && matches!(found, Ty::List(_)) {
                        open_list = Some((lowered.len(), found.clone()));
                    }
                    let draft = match &found {
                        Ty::List(found_item) => {
                            item = Some(match item {
                                Some(hint) => found_item.fill(&hint),
                                None => found_item.as_ref().clone(),
                            });
                            draft
                        }
                        Ty::Hole => {
                            item = item.or(Some(Ty::Hole));
                            draft
                        }
                        Ty::Unknown => {
                            item = item.or(Some(Ty::Unknown));
                            draft
                        }
                        other => {
                            let mismatch = self.error(
                                Code::TypeMismatch,
                                value.span,
                                format!("expected a List, found {other}"),
                            );
                            Draft::Ready(self.refused(draft, mismatch))
                        }
                    };
                    lowered.push((*mode, draft, value.span));
                    continue;
                }
                Slot::ItemOfList => match item
                    .as_ref()
                    .filter(|item| !item.has_failed_part() && !item.has_holes())
                {
                    Some(known) => self.check_argument(value, Expected::of(known)),
                    None => {
                        self.infer_unwanted_argument(value);
                        Typed {
                            ty: Ty::Unknown,
                            expr: Err(self.failed_already(value.span)),
                        }
                    }
                },
                Slot::StrOrList => {
                    let (found, measured) = self.measured(value);
                    target = Some(measured);
                    found
                }
            };
            lowered.push((*mode, Draft::Ready(checked.expr), value.span));
        }
        let refused = lowered
            .iter()
            .any(|(_, draft, _)| matches!(draft, Draft::Ready(Err(_))));
        if let Some((index, found)) = open_list.filter(|_| !refused) {
            let (mode, draft, list_span) = lowered.remove(index);
            let list = self.settled(found, Expected::Free, list_span);
            if list.is_unknown() {
                item = Some(Ty::Unknown);
            }
            let draft = if accepts(&draft, &list) {
                draft
            } else {
                Draft::Ready(self.lower(draft, &list))
            };
            lowered.insert(index, (mode, draft, list_span));
        }
        let item = item.unwrap_or(Ty::Unknown);
        let ty = match builtin.returns {
            Returns::Int => Ty::Int,
            Returns::Str => Ty::Str,
            Returns::Bool => Ty::Bool,
            Returns::Unit => Ty::Unit,
            Returns::ListOfStr => Ty::list(Ty::Str),
            Returns::OptionOfInt => Ty::option(Ty::Int),
            Returns::OptionOfItem => Ty::option(item),
            Returns::LineOrIoError => Ty::result(Ty::option(Ty::Str), self.globals.io_error()),
            Returns::StrOrIoError => Ty::result(Ty::Str, self.globals.io_error()),
            Returns::UnitOrIoError => Ty::result(Ty::Unit, self.globals.io_error()),
        };
        let target = target.unwrap_or_else(|| {
            let what = format!("the argument of `{}`", builtin.name);
            Err(self.unresolved(&Ty::Unknown, span, &what, None))
        });
        let refused = lowered
            .iter()
            .any(|(_, draft, _)| matches!(draft, Draft::Ready(Err(_))));
        if waiting
            && !refused
            && let Ok(target) = target
        {
            let step = Step::Get {
                target,
                args: lowered,
            };
            return (ty.clone(), pending(&ty, step, span));
        }
        let args: Vec<Lowered<resolved::Arg>> = lowered
            .into_iter()
            .map(|(mode, draft, span)| {
                let value = self.lower(draft, &Ty::Unknown);
                self.argument(mode, value, span)
            })
            .collect();
        let args: Lowered<Vec<resolved::Arg>> = args.into_iter().collect();
        let kind = both(target, args).map(|(target, args)| resolved::ExprKind::Call {
            callee: Callee::Builtin(target),
            args,
        });
        (ty.clone(), ready(&ty, kind, span))
    }

    fn output(&mut self, value: &Expr) -> Typed {
        if let Some(unnamed) = self.unnamed_handle(value, "Stdout or Stderr") {
            return unnamed;
        }
        let found = self.infer_argument(value, Expected::Free);
        if !matches!(
            found.ty,
            Ty::Handle(Handle::Stdout | Handle::Stderr) | Ty::Unknown
        ) {
            let mismatch = self.error(
                Code::TypeMismatch,
                value.span,
                format!("expected Stdout or Stderr, found {}", found.ty),
            );
            return Typed {
                ty: Ty::Unknown,
                expr: Err(mismatch),
            };
        }
        found
    }

    fn record(&mut self, name: &Ident, given: &[(Ident, Expr)], span: Span) -> Found {
        let globals = self.globals;
        let Some((declared, record)) = globals.record_named(&name.text) else {
            let unknown = self.error(
                Code::UnknownType,
                name.span,
                format!("unknown record `{}`", name.text),
            );
            for (_, value) in given {
                self.infer_unwanted(value);
            }
            return rejected(unknown);
        };
        let mut seen = HashSet::new();
        let mut fields = Vec::with_capacity(given.len());
        for (field, value) in given {
            let seen_before = !seen.insert(field.text.as_str());
            if seen_before {
                let twice = self.error(
                    Code::RecordFieldMismatch,
                    field.span,
                    format!("field `{}` is given twice", field.text),
                );
                fields.push(Err(twice));
            }
            match record.field(&field.text) {
                Some(_) if seen_before => self.infer_unwanted(value),
                Some((position, ty)) => {
                    let checked = self.check_expr(value, Expected::of(ty));
                    fields.push(checked.expr.map(|value| (position, value)));
                }
                None => {
                    let unknown = self.error(
                        Code::RecordFieldMismatch,
                        field.span,
                        format!("record `{}` has no field `{}`", name.text, field.text),
                    );
                    self.infer_unwanted(value);
                    fields.push(Err(unknown));
                }
            }
        }
        let missing: Vec<String> = record
            .fields()
            .filter(|(field, _)| !seen.contains(field))
            .map(|(field, _)| format!("`{field}`"))
            .collect();
        if !missing.is_empty() {
            let short = self.error(
                Code::RecordFieldMismatch,
                span,
                format!("`{}` is missing field(s) {}", name.text, missing.join(", ")),
            );
            fields.push(Err(short));
        }
        let fields: Lowered<Vec<(usize, resolved::Expr)>> = fields.into_iter().collect();
        (
            Ty::Record(declared.clone()),
            fields.map(|fields| resolved::ExprKind::Record {
                shape: globals.record_shape(declared).clone(),
                declared: declared.clone(),
                fields,
            }),
        )
    }

    fn choice_option(
        &mut self,
        choice: &Ident,
        option: &Ident,
        args: &[Expr],
        span: Span,
    ) -> Found {
        let globals = self.globals;
        let Some((declared, definition)) = globals.choice_named(&choice.text) else {
            let unknown = self.error(
                Code::UnknownType,
                choice.span,
                format!("unknown choice `{}`", choice.text),
            );
            for arg in args {
                self.infer_unwanted(arg);
            }
            return rejected(unknown);
        };
        let ty = Ty::Choice(declared.clone());
        let Some((position, payload)) = definition.option(&option.text) else {
            let unknown = self.error(
                Code::UnknownOption,
                option.span,
                format!("choice `{}` has no option `{}`", choice.text, option.text),
            );
            for arg in args {
                self.infer_unwanted(arg);
            }
            return (ty, Err(unknown));
        };
        let count = if payload.len() == args.len() {
            Ok(())
        } else {
            Err(self.error(
                Code::WrongOptionValueCount,
                span,
                format!(
                    "`{}.{}` carries {} value(s), found {}",
                    choice.text,
                    option.text,
                    payload.len(),
                    args.len()
                ),
            ))
        };
        let values: Lowered<Vec<resolved::Expr>> = args
            .iter()
            .zip(payload)
            .map(|(arg, slot)| self.check_expr(arg, Expected::of(slot)).expr)
            .collect::<Vec<_>>()
            .into_iter()
            .collect();
        for surplus in args.iter().skip(payload.len()) {
            self.infer_unwanted(surplus);
        }
        (
            ty,
            both(count, values).map(|((), values)| resolved::ExprKind::Variant {
                shape: globals.choice_shape(declared).clone(),
                declared: declared.clone(),
                option: position,
                values,
            }),
        )
    }

    fn wrapped(
        &mut self,
        wrapper: Wrapper,
        value: &Expr,
        expected: Expected<'_>,
        span: Span,
    ) -> (Ty, Draft) {
        let (wanted_value, wanted_ok, wanted_err) = match expected.ty() {
            Some(Ty::Option(inner)) => (Some(inner.as_ref().clone()), None, None),
            Some(Ty::Result(ok, err)) => {
                (None, Some(ok.as_ref().clone()), Some(err.as_ref().clone()))
            }
            _ => (None, None, None),
        };
        let wanted = match wrapper {
            Wrapper::Some => wanted_value.as_ref(),
            Wrapper::Ok => wanted_ok.as_ref(),
            Wrapper::Err => wanted_err.as_ref(),
        };
        let (carried, value) = self.draft(value, wanted.map_or(Expected::Deferred, Expected::of));
        let ty = match wrapper {
            _ if carried.has_failed_part() => Ty::Unknown,
            Wrapper::Some => Ty::option(carried),
            Wrapper::Ok => Ty::result(carried, wanted_err.unwrap_or(Ty::Hole)),
            Wrapper::Err => Ty::result(wanted_ok.unwrap_or(Ty::Hole), carried),
        };
        let step = Step::Wrapped {
            wrapper,
            value: Box::new(value),
        };
        (ty.clone(), pending(&ty, step, span))
    }

    pub(crate) fn cannot_infer(&mut self, span: Span, what: &str, example: &str) -> Ty {
        if self.reading_unwanted() && self.rejected_before().is_some() {
            return Ty::Unknown;
        }
        self.error(Code::CannotInfer, span, format!("cannot infer the full type of {what}; write the type, as in `let x: {example} = ...;`"));
        Ty::Unknown
    }

    fn list(&mut self, items: &[Expr], expected: Expected<'_>, span: Span) -> (Ty, Draft) {
        let hinted = match expected.ty() {
            Some(Ty::List(item)) => Some(item.as_ref()),
            _ => None,
        };
        let hint = hinted.map_or(Expected::Deferred, Expected::of);
        let mut types = Vec::with_capacity(items.len());
        let mut drafts = Vec::with_capacity(items.len());
        for value in items {
            let (ty, draft) = self.draft(value, hint);
            types.push(ty);
            drafts.push(draft);
        }
        let ty = match Ty::merged(&types) {
            Some(merged) if Ty::any_failed(&types) => {
                let survivors = without_holes(Some(merged));
                return (Ty::Unknown, self.abandoned(drafts, &survivors, span));
            }
            Some(Ty::Hole) if items.is_empty() => Ty::list(hinted.cloned().unwrap_or(Ty::Hole)),
            Some(merged) if drafts.iter().all(|draft| accepts(draft, &merged)) => Ty::list(merged),
            Some(merged) => {
                let survivors = without_holes(Some(merged));
                return (Ty::Unknown, self.abandoned(drafts, &survivors, span));
            }
            None => {
                let mut distinct: Vec<String> = Vec::new();
                for ty in &types {
                    let shown = ty.to_string();
                    if !distinct.contains(&shown) {
                        distinct.push(shown);
                    }
                }
                self.error(
                    Code::TypeMismatch,
                    span,
                    format!(
                        "the items of a list have one type, but these items are {}",
                        distinct.join(", ")
                    ),
                );
                return (Ty::Unknown, self.abandoned(drafts, &Ty::Unknown, span));
            }
        };
        let step = Step::List { items: drafts };
        (ty.clone(), pending(&ty, step, span))
    }
}

#[cfg(test)]
mod tests {
    use pappaya_syntax::ast::Compare;

    use super::*;

    #[test]
    fn an_operation_needs_operands_it_is_defined_on() {
        assert_eq!(operation(BinOp::Arith(Arith::Rem), &Ty::Float), None);
        assert_eq!(operation(BinOp::Arith(Arith::Sub), &Ty::Str), None);
        assert_eq!(operation(BinOp::Compare(Compare::Lt), &Ty::Bool), None);
        assert_eq!(
            operation(BinOp::Arith(Arith::Add), &Ty::Str),
            Some(Operation::Concat)
        );
    }
}
