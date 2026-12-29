use std::cmp::Ordering;
use std::convert::Infallible;
use std::ops::Range;

use pappaya_diag::Span;
use pappaya_resolved::{
    Arg, Arith, Block, Callee, Case, Compare, Equality, Expr, ExprKind, FloatArith, Function,
    Input, Lit, LocalId, Logic, Number, Operation, Ordered, Pattern, Place, Program, Step, Stmt,
    Wrapper,
};
use pappaya_syntax::deep;

use crate::builtins::{call_builtin, price_before_call};
use crate::host::Host;
use crate::io::IoContext;
use crate::value::{Price, Value, wide};
use crate::{Abort, BYTES_PER_STEP, Halt, MAX_CALL_DEPTH, Reason};

pub(crate) trait Budget {
    type Spent;
    const COUNTS: bool;
    fn spend(&mut self, steps: Option<u64>) -> Result<(), Self::Spent>;
}

pub(crate) struct Unlimited;

impl Budget for Unlimited {
    type Spent = Infallible;
    const COUNTS: bool = false;

    fn spend(&mut self, _: Option<u64>) -> Result<(), Infallible> {
        Ok(())
    }
}

pub(crate) struct Limited(pub(crate) u64);

pub(crate) struct OutOfSteps;

impl Budget for Limited {
    type Spent = OutOfSteps;
    const COUNTS: bool = true;

    fn spend(&mut self, steps: Option<u64>) -> Result<(), OutOfSteps> {
        let steps = steps.ok_or(OutOfSteps)?;
        self.0 = self.0.checked_sub(steps).ok_or(OutOfSteps)?;
        Ok(())
    }
}

const LARGEST_ALLOCATION: u128 = wide(isize::MAX.unsigned_abs());

pub(crate) fn steps_for(price: Price, largest_allocation: u128) -> Option<u64> {
    if price.largest_buffer > largest_allocation {
        return None;
    }
    u64::try_from(price.weight / wide(BYTES_PER_STEP)).ok()
}

pub(crate) enum Stop<S> {
    Halt(Halt),
    Spent(S),
}

enum Unwind<S> {
    Halt(Halt),
    Spent(S),
    Return(Value),
}

impl<S> From<Stop<S>> for Unwind<S> {
    fn from(stop: Stop<S>) -> Self {
        match stop {
            Stop::Halt(halt) => Unwind::Halt(halt),
            Stop::Spent(spent) => Unwind::Spent(spent),
        }
    }
}

impl<S> From<Abort> for Unwind<S> {
    fn from(abort: Abort) -> Self {
        Unwind::Halt(Halt::Abort(abort))
    }
}

impl<S> From<Halt> for Unwind<S> {
    fn from(halt: Halt) -> Self {
        Unwind::Halt(halt)
    }
}

type Flow<T, B> = Result<T, Unwind<<B as Budget>::Spent>>;

fn literal_value(literal: &Lit) -> Value {
    match literal {
        Lit::Int(n) => Value::Int(*n),
        Lit::Float(x) => Value::Float(*x),
        Lit::Bool(b) => Value::Bool(*b),
        Lit::Str(s) => Value::Str(s.clone()),
        Lit::Unit => Value::Unit,
    }
}

enum Reach {
    Field(usize),
    Index(i64, Span),
}

struct Reached {
    root: LocalId,
    steps: Vec<Reach>,
}

fn list_slot(length: usize, index: i64, span: Span) -> Result<usize, Abort> {
    usize::try_from(index)
        .ok()
        .filter(|i| *i < length)
        .ok_or_else(|| {
            Abort::new(
                span,
                Reason::NoItem {
                    position: index,
                    items: length,
                },
            )
        })
}

fn item_mut(list: &mut Value, index: i64, span: Span) -> Result<&mut Value, Halt> {
    let items = list.items_mut()?;
    let slot = list_slot(items.len(), index, span)?;
    Ok(&mut items[slot])
}

fn into_item(mut list: Value, index: i64, span: Span) -> Result<Value, Halt> {
    let slot = list_slot(list.items()?.len(), index, span)?;
    list.moved_or_cloned_item(slot)
}

fn step_into<'v>(value: &'v mut Value, step: &Reach) -> Result<&'v mut Value, Halt> {
    match step {
        Reach::Field(position) => value.field_mut(*position),
        Reach::Index(index, span) => item_mut(value, *index, *span),
    }
}

struct Frame {
    slots: Vec<Value>,
}

impl Frame {
    fn new(function: &Function, mut args: Vec<Value>) -> Frame {
        args.resize_with(function.locals, || Value::Unit);
        Frame { slots: args }
    }

    fn slot(&mut self, local: LocalId) -> &mut Value {
        &mut self.slots[local.0]
    }

    fn bind(&mut self, local: LocalId, value: Value) {
        *self.slot(local) = value;
    }

    fn free(&mut self, slots: Range<usize>) {
        for slot in &mut self.slots[slots] {
            drop(slot.used_up());
        }
    }

    fn into_params(mut self, count: usize) -> Vec<Value> {
        self.slots.truncate(count);
        self.slots
    }

    fn reach(&mut self, place: &Reached) -> Result<&mut Value, Halt> {
        let mut slot = self.slot(place.root);
        for step in &place.steps {
            slot = step_into(slot, step)?;
        }
        Ok(slot)
    }
}

pub(crate) struct Interpreter<'p, 'h, B> {
    program: &'p Program,
    host: &'h mut dyn Host,
    depth: usize,
    budget: B,
}

impl<'p, 'h, B: Budget> Interpreter<'p, 'h, B> {
    pub(crate) fn new(program: &'p Program, host: &'h mut dyn Host, budget: B) -> Self {
        Interpreter {
            program,
            host,
            depth: 0,
            budget,
        }
    }

    fn spend_step(&mut self) -> Flow<(), B> {
        self.spend_steps(1)
    }

    fn spend_steps(&mut self, count: u64) -> Flow<(), B> {
        self.budget.spend(Some(count)).map_err(Unwind::Spent)
    }

    fn pay(&mut self, price: impl FnOnce() -> Price) -> Flow<(), B> {
        if !B::COUNTS {
            return Ok(());
        }
        self.budget
            .spend(steps_for(price(), LARGEST_ALLOCATION))
            .map_err(Unwind::Spent)
    }

    pub(crate) fn run_main(mut self) -> Result<Value, Stop<B::Spent>> {
        let main = self.program.function(self.program.main());
        let arguments = self
            .program
            .inputs()
            .iter()
            .map(|input| match input {
                Input::Handle(handle) => Value::Handle(*handle),
                Input::Arguments => {
                    Value::list_of(self.host.arguments().into_iter().map(Value::Str).collect())
                }
            })
            .collect();
        let result = self.call_function(main, arguments, main.span);
        crate::io::deliver_stdout(self.host).map_err(|error| Stop::Halt(error.into()))?;
        result.map(|(value, _)| value)
    }

    fn call_function(
        &mut self,
        function: &'p Function,
        args: Vec<Value>,
        span: Span,
    ) -> Result<(Value, Vec<Value>), Stop<B::Spent>> {
        let mut frame = Frame::new(function, args);
        let result = match self.counted(span, |interpreter| {
            interpreter.spend_step()?;
            interpreter.block(&mut frame, &function.body)
        }) {
            Ok(()) => Value::Unit,
            Err(Unwind::Return(value)) => value,
            Err(Unwind::Halt(halt)) => return Err(Stop::Halt(halt)),
            Err(Unwind::Spent(spent)) => return Err(Stop::Spent(spent)),
        };
        Ok((result, frame.into_params(function.params)))
    }

    fn counted<T, E: From<Abort>>(
        &mut self,
        span: Span,
        call: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        if self.depth >= MAX_CALL_DEPTH {
            return Err(E::from(Abort::new(span, Reason::CallsTooDeep)));
        }
        self.depth += 1;
        let outcome = call(self);
        self.depth -= 1;
        outcome
    }

    fn block(&mut self, frame: &mut Frame, block: &'p Block) -> Flow<(), B> {
        deep(|| {
            block
                .statements
                .iter()
                .try_for_each(|statement| self.statement(frame, statement))?;
            frame.free(block.locals.clone());
            Ok(())
        })
    }

    fn statement(&mut self, frame: &mut Frame, statement: &'p Stmt) -> Flow<(), B> {
        self.spend_step()?;
        match statement {
            Stmt::Let { local, value } => {
                let value = self.eval(frame, value)?;
                frame.bind(*local, value);
                Ok(())
            }
            Stmt::Assign { target, value } => self.assign(frame, target, value),
            Stmt::Return { value, .. } => {
                let value = match value {
                    Some(value) => self.eval(frame, value)?,
                    None => Value::Unit,
                };
                Err(Unwind::Return(value))
            }
            Stmt::If {
                arms, otherwise, ..
            } => self.run_if(frame, arms, otherwise),
            Stmt::While { condition, body } => {
                while self.truth(frame, condition)? {
                    self.spend_step()?;
                    self.block(frame, body)?;
                }
                Ok(())
            }
            Stmt::For { item, list, body } => self.run_for(frame, *item, list, body),
            Stmt::Match { scrutinee, cases } => {
                let value = self.eval(frame, scrutinee)?;
                self.run_match(frame, &value, cases)
            }
            Stmt::Expr(expr) => self.eval(frame, expr).map(drop),
        }
    }

    fn assign(&mut self, frame: &mut Frame, target: &'p Place, value: &'p Expr) -> Flow<(), B> {
        let place = self.reached(frame, target)?;
        let value = self.eval(frame, value)?;
        *frame.reach(&place)? = value;
        Ok(())
    }

    fn run_if(
        &mut self,
        frame: &mut Frame,
        arms: &'p [(Expr, Block)],
        otherwise: &'p Block,
    ) -> Flow<(), B> {
        for (condition, body) in arms {
            if self.truth(frame, condition)? {
                return self.block(frame, body);
            }
        }
        self.block(frame, otherwise)
    }

    fn run_for(
        &mut self,
        frame: &mut Frame,
        item: LocalId,
        list: &'p Expr,
        body: &'p Block,
    ) -> Flow<(), B> {
        let mut list = self.eval(frame, list)?;
        for slot in 0..list.items()?.len() {
            self.spend_step()?;
            frame.bind(item, list.moved_or_cloned_item(slot)?);
            self.block(frame, body)?;
        }
        drop(frame.slot(item).used_up());
        Ok(())
    }

    fn run_match(&mut self, frame: &mut Frame, value: &Value, cases: &'p [Case]) -> Flow<(), B> {
        for case in cases {
            if let Some(bound) = case_values(&case.pattern, value)? {
                for (local, carried) in bound {
                    frame.bind(local, carried);
                }
                self.block(frame, &case.body)?;
                frame.free(case.locals.clone());
                return Ok(());
            }
        }
        Ok(())
    }

    fn truth(&mut self, frame: &mut Frame, condition: &'p Expr) -> Flow<bool, B> {
        Ok(self.eval(frame, condition)?.bool()?)
    }

    fn int(&mut self, frame: &mut Frame, expr: &'p Expr) -> Flow<i64, B> {
        Ok(self.eval(frame, expr)?.int()?)
    }

    fn eval(&mut self, frame: &mut Frame, expr: &'p Expr) -> Flow<Value, B> {
        deep(|| self.eval_kind(frame, expr))
    }

    fn eval_kind(&mut self, frame: &mut Frame, expr: &'p Expr) -> Flow<Value, B> {
        match &expr.kind {
            ExprKind::Literal(literal) => Ok(literal_value(literal)),
            ExprKind::Local(local) => {
                let slot = frame.slot(*local);
                self.pay(|| Price::of_weight(slot.weight()))?;
                Ok(slot.clone())
            }
            ExprKind::Negate(number, operand) => {
                let operand = self.eval(frame, operand)?;
                Ok(negate(*number, &operand, expr.span)?)
            }
            ExprKind::Not(operand) => Ok(Value::Bool(!self.truth(frame, operand)?)),
            ExprKind::Binary {
                operation,
                left,
                right,
            } => self.binary(frame, *operation, left, right, expr.span),
            ExprKind::Field { record, field, .. } => {
                Ok(self.eval(frame, record)?.into_field(*field)?)
            }
            ExprKind::Index { list, index } => {
                let list = self.eval(frame, list)?;
                let position = self.int(frame, index)?;
                Ok(into_item(list, position, index.span)?)
            }
            ExprKind::Try(inner) => self.eval(frame, inner)?.into_ok()?.map_err(Unwind::Return),
            ExprKind::Call { callee, args } => self.call(frame, *callee, args, expr.span),
            ExprKind::Record { shape, fields, .. } => {
                let mut given = Vec::with_capacity(fields.len());
                for (position, value) in fields {
                    given.push((*position, self.eval(frame, value)?));
                }
                given.sort_by_key(|(position, _)| *position);
                Ok(Value::Record {
                    shape: shape.clone(),
                    fields: given.into_iter().map(|(_, value)| value).collect(),
                })
            }
            ExprKind::None => Ok(Value::Option(None)),
            ExprKind::Wrapped { wrapper, value } => {
                let value = self.eval(frame, value)?;
                Ok(match wrapper {
                    Wrapper::Some => Value::some(value),
                    Wrapper::Ok => Value::ok(value),
                    Wrapper::Err => Value::err(value),
                })
            }
            ExprKind::Variant {
                shape,
                option,
                values,
                ..
            } => Ok(Value::Choice {
                shape: shape.clone(),
                option: *option,
                values: self.eval_all(frame, values)?,
            }),
            ExprKind::List(items) => Ok(Value::list_of(self.eval_all(frame, items)?)),
        }
    }

    fn eval_all(&mut self, frame: &mut Frame, exprs: &'p [Expr]) -> Flow<Vec<Value>, B> {
        exprs.iter().map(|expr| self.eval(frame, expr)).collect()
    }

    fn operands(
        &mut self,
        frame: &mut Frame,
        left: &'p Expr,
        right: &'p Expr,
    ) -> Flow<(Value, Value), B> {
        let left = self.eval(frame, left)?;
        let right = self.eval(frame, right)?;
        Ok((left, right))
    }

    fn binary(
        &mut self,
        frame: &mut Frame,
        operation: Operation,
        left: &'p Expr,
        right: &'p Expr,
        span: Span,
    ) -> Flow<Value, B> {
        let value = match operation {
            Operation::Logic(Logic::And) => {
                Value::Bool(self.truth(frame, left)? && self.truth(frame, right)?)
            }
            Operation::Logic(Logic::Or) => {
                Value::Bool(self.truth(frame, left)? || self.truth(frame, right)?)
            }
            Operation::Equality(equality) => {
                let (left, right) = self.operands(frame, left, right)?;
                Value::Bool(match equality {
                    Equality::Eq => left == right,
                    Equality::Ne => left != right,
                })
            }
            Operation::IntArith(op) => {
                let (left, right) = self.operands(frame, left, right)?;
                integer(op, left.int()?, right.int()?, span)?
            }
            Operation::FloatArith(op) => {
                let (left, right) = self.operands(frame, left, right)?;
                Value::Float(float(op, left.float()?, right.float()?))
            }
            Operation::Concat => {
                let (left, right) = self.operands(frame, left, right)?;
                let (left, right) = (left.text()?, right.text()?);
                self.pay(|| Price::of_text(wide(left.len()) + wide(right.len())))?;
                let mut joined = String::with_capacity(left.len() + right.len());
                joined.push_str(left);
                joined.push_str(right);
                Value::Str(joined)
            }
            Operation::Compare(compare, ordered) => {
                let (left, right) = self.operands(frame, left, right)?;
                Value::Bool(holds(compare, ordering(ordered, &left, &right)?))
            }
        };
        Ok(value)
    }

    fn call(
        &mut self,
        frame: &mut Frame,
        callee: Callee,
        args: &'p [Arg],
        span: Span,
    ) -> Flow<Value, B> {
        let mut places = Vec::with_capacity(args.len());
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            match arg {
                Arg::Value(value) => {
                    values.push(self.eval(frame, value)?);
                    places.push(None);
                }
                Arg::Inout(place) => {
                    values.push(Value::Unit);
                    places.push(Some(self.reached(frame, place)?));
                }
            }
        }
        for (value, place) in values.iter_mut().zip(&places) {
            if let Some(place) = place {
                *value = frame.reach(place)?.used_up();
            }
        }
        let (result, final_values) = match callee {
            Callee::Function(id) => {
                let function = self.program.function(id);
                self.call_function(function, values, span)?
            }
            Callee::Builtin(builtin) => {
                let program = self.program;
                let (result, prepaid) = self.counted(span, |interpreter| -> Flow<_, B> {
                    let price = if B::COUNTS {
                        price_before_call(builtin, &values)?
                    } else {
                        None
                    };
                    if let Some(price) = price {
                        interpreter.pay(|| price)?;
                    }
                    let mut io = IoContext {
                        host: &mut *interpreter.host,
                        io_error: program.io_error(),
                    };
                    let result = call_builtin(builtin, &mut values, span, &mut io)?;
                    Ok((result, price.is_some()))
                })?;
                if !prepaid {
                    self.pay(|| Price::of_weight(result.weight()))?;
                }
                (result, values)
            }
        };
        for (place, value) in places.iter().zip(final_values) {
            if let Some(place) = place {
                *frame.reach(place)? = value;
            }
        }
        Ok(result)
    }

    fn reached(&mut self, frame: &mut Frame, place: &'p Place) -> Flow<Reached, B> {
        let mut reached = Reached {
            root: place.root,
            steps: Vec::with_capacity(place.steps.len()),
        };
        for step in &place.steps {
            if let Step::Index(index) = step
                && !cannot_abort(index)
            {
                frame.reach(&reached)?;
            }
            reached.steps.push(match step {
                Step::Field(_, position) => Reach::Field(*position),
                Step::Index(index) => Reach::Index(self.int(frame, index)?, index.span),
            });
        }
        frame.reach(&reached)?;
        Ok(reached)
    }
}

fn wrong_arity(option: usize, binds: usize, carried: usize) -> Halt {
    Halt::Malformed(format!(
        "this program was not proven by the checker: a pattern for option {option} takes {binds} value(s), but the value carries {carried}"
    ))
}

fn cannot_abort(index: &Expr) -> bool {
    matches!(index.kind, ExprKind::Literal(_) | ExprKind::Local(_))
}

fn case_values(pattern: &Pattern, value: &Value) -> Result<Option<Vec<(LocalId, Value)>>, Halt> {
    let carried_by = |bind: &Option<LocalId>, carried: &Value| {
        bind.iter().map(|local| (*local, carried.clone())).collect()
    };
    let bound = match (pattern, value) {
        (Pattern::Wildcard, _) => Some(Vec::new()),
        (Pattern::Literal(literal), value) => (literal_value(literal) == *value).then(Vec::new),
        (Pattern::None, Value::Option(None)) => Some(Vec::new()),
        (
            Pattern::Wrapped {
                wrapper: Wrapper::Some,
                bind,
            },
            Value::Option(Some(carried)),
        )
        | (
            Pattern::Wrapped {
                wrapper: Wrapper::Ok,
                bind,
            },
            Value::Result(Ok(carried)),
        )
        | (
            Pattern::Wrapped {
                wrapper: Wrapper::Err,
                bind,
            },
            Value::Result(Err(carried)),
        ) => Some(carried_by(bind, carried)),
        (
            Pattern::Variant { option, binds, .. },
            Value::Choice {
                option: found,
                values,
                ..
            },
        ) if option == found => {
            if binds.len() != values.len() {
                return Err(wrong_arity(*option, binds.len(), values.len()));
            }
            Some(
                binds
                    .iter()
                    .enumerate()
                    .filter_map(|(at, bind)| bind.map(|local| (local, values[at].clone())))
                    .collect(),
            )
        }
        _ => None,
    };
    Ok(bound)
}

fn negate(number: Number, operand: &Value, span: Span) -> Result<Value, Halt> {
    match number {
        Number::Int => operand
            .int()?
            .checked_neg()
            .map(Value::Int)
            .ok_or_else(|| Abort::new(span, Reason::NegativeOverflow).into()),
        Number::Float => Ok(Value::Float(-operand.float()?)),
    }
}

fn integer(op: Arith, a: i64, b: i64, span: Span) -> Result<Value, Abort> {
    let overflow = || {
        Abort::new(
            span,
            Reason::Overflow {
                left: a,
                operation: operation_of(op),
                right: b,
            },
        )
    };
    let by_zero = || Abort::new(span, Reason::DivisionByZero);
    let value = match op {
        Arith::Add => a.checked_add(b).ok_or_else(overflow)?,
        Arith::Sub => a.checked_sub(b).ok_or_else(overflow)?,
        Arith::Mul => a.checked_mul(b).ok_or_else(overflow)?,
        Arith::Div if b == 0 => return Err(by_zero()),
        Arith::Div => a.checked_div(b).ok_or_else(overflow)?,
        Arith::Rem if b == 0 => return Err(by_zero()),
        Arith::Rem => a.wrapping_rem(b),
    };
    Ok(Value::Int(value))
}

fn operation_of(op: Arith) -> pappaya_rt::Operation {
    match op {
        Arith::Add => pappaya_rt::Operation::Plus,
        Arith::Sub => pappaya_rt::Operation::Minus,
        Arith::Mul => pappaya_rt::Operation::Times,
        Arith::Div => pappaya_rt::Operation::DividedBy,
        Arith::Rem => pappaya_rt::Operation::Remainder,
    }
}

fn float(op: FloatArith, a: f64, b: f64) -> f64 {
    match op {
        FloatArith::Add => a + b,
        FloatArith::Sub => a - b,
        FloatArith::Mul => a * b,
        FloatArith::Div => a / b,
    }
}

fn ordering(ordered: Ordered, left: &Value, right: &Value) -> Result<Option<Ordering>, Halt> {
    Ok(match ordered {
        Ordered::Int => Some(left.int()?.cmp(&right.int()?)),
        Ordered::Float => left.float()?.partial_cmp(&right.float()?),
        Ordered::Str => Some(left.text()?.cmp(right.text()?)),
    })
}

fn holds(compare: Compare, ordering: Option<Ordering>) -> bool {
    matches!(
        (compare, ordering),
        (Compare::Lt, Some(Ordering::Less))
            | (Compare::Le, Some(Ordering::Less | Ordering::Equal))
            | (Compare::Gt, Some(Ordering::Greater))
            | (Compare::Ge, Some(Ordering::Greater | Ordering::Equal))
    )
}

#[cfg(test)]
mod tests {
    use pappaya_check::check;
    use pappaya_syntax::parse;

    use super::*;
    use crate::host::MemoryHost;
    use crate::value::tally;

    #[test]
    fn a_buffer_past_the_largest_allocation_is_refused_and_weight_alone_is_billed() {
        let program = check(&parse("function main() {}").expect("parses")).expect("checks");
        let mut host = MemoryHost::default();
        let mut interpreter = Interpreter::new(&program, &mut host, Limited(u64::MAX));
        let buffer = |largest_buffer| Price {
            weight: largest_buffer,
            largest_buffer,
        };
        assert!(interpreter.pay(|| buffer(LARGEST_ALLOCATION)).is_ok());
        assert!(matches!(
            interpreter.pay(|| buffer(LARGEST_ALLOCATION + 1)),
            Err(Unwind::Spent(OutOfSteps))
        ));
        let mut interpreter = Interpreter::new(&program, &mut host, Limited(u64::MAX));
        assert!(
            interpreter
                .pay(|| Price::of_weight(LARGEST_ALLOCATION + 1))
                .is_ok()
        );
    }

    #[test]
    fn a_block_a_for_item_and_a_match_binding_are_freed_when_they_end() {
        let source = "function main() -> Int {\n    let a = [1];\n    if true { let b = [2]; }\n    for x in [3] { let y = x; }\n    match Some([4]) {\n        Some(z) => { let w = z; }\n        None => {}\n    }\n    return 0;\n}\n";
        let program = check(&parse(source).expect("parses")).expect("checks");
        let main = program.function(program.main());
        assert_eq!(main.locals, 3);
        let mut host = MemoryHost::default();
        let mut interpreter = Interpreter::new(&program, &mut host, Unlimited);
        let mut frame = Frame::new(main, Vec::new());
        let (_, before_return) = main.body.statements.split_last().expect("statements");
        for statement in before_return {
            assert!(interpreter.statement(&mut frame, statement).is_ok());
            assert_eq!(frame.slots[0], Value::list_of(vec![Value::Int(1)]));
            assert!(
                frame.slots[1..].iter().all(|slot| *slot == Value::Unit),
                "{:?}",
                frame.slots
            );
        }
    }

    #[test]
    fn summing_a_list_by_index_copies_no_list_items_at_any_size() {
        let source = include_str!("../../../bench/programs/index-sum.papx");
        let program = check(&parse(source).expect("parses")).expect("checks");
        let mut cloned = Vec::new();
        for count in [4_000_i64, 8_000, 16_000, 32_000] {
            let mut host = MemoryHost {
                arguments: vec![count.to_string()],
                ..MemoryHost::default()
            };
            let (sum, tally) = tally::counted(|| crate::run_main(&program, &mut host));
            let expected = Value::ok(Value::Int(count * (count + 1) / 2));
            assert_eq!(sum, Ok(expected), "{count} items");
            assert_eq!(tally.items_copied, 0, "{count} items: list items copied");
            cloned.push(tally.values_cloned);
        }
        let growth: Vec<usize> = cloned.windows(2).map(|pair| pair[1] - pair[0]).collect();
        assert!(
            growth.windows(2).all(|pair| pair[1] == 2 * pair[0]),
            "values cloned at 4,000, 8,000, 16,000 and 32,000 items, {cloned:?}, do not grow in step with the list"
        );
    }
}
