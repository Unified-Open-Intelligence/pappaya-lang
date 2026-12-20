use std::cell::Cell;
use std::fmt;
use std::ops::Range;

use pappaya_syntax::deep;

use crate::{
    Arg, Block, Callee, ChoiceShape, Expr, ExprKind, Function, IoFailure, LocalId, Pattern, Place,
    Program, Step, Stmt,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Malformed {
    pub function: Option<String>,
    pub problem: String,
}

impl fmt::Display for Malformed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.function {
            Some(function) => write!(f, "in `{function}`: {}", self.problem),
            None => write!(f, "{}", self.problem),
        }
    }
}

impl std::error::Error for Malformed {}

pub(crate) fn wellformed(program: &Program) -> Result<(), Malformed> {
    if let Some(problem) = io_error_problem(&program.io_error) {
        return Err(Malformed {
            function: None,
            problem,
        });
    }
    let entry = program
        .functions
        .get(program.entry.function.0)
        .ok_or_else(|| Malformed {
            function: None,
            problem: format!(
                "the entry is function {} of {}",
                program.entry.function.0,
                program.functions.len()
            ),
        })?;
    if program.entry.inputs.len() != entry.params {
        return Err(Malformed {
            function: Some(entry.name.clone()),
            problem: format!(
                "the entry asks for {} inputs but takes {} parameters",
                program.entry.inputs.len(),
                entry.params
            ),
        });
    }
    program.functions.iter().try_for_each(|function| {
        Walk {
            program,
            function,
            in_use: Cell::new(function.params),
            most_in_use: Cell::new(function.params),
        }
        .function()
        .map_err(|problem| Malformed {
            function: Some(function.name.clone()),
            problem,
        })
    })
}

fn io_error_problem(given: &ChoiceShape) -> Option<String> {
    let expected = IoFailure::shape();
    let mut problems = Vec::new();
    if given.name() != expected.name() {
        problems.push(format!(
            "the I/O error choice is named `{}`, not `{}`",
            given.name(),
            expected.name()
        ));
    }
    let options: Vec<&str> = given.options().collect();
    let expected_options: Vec<&str> = expected.options().collect();
    if options != expected_options {
        problems.push(format!(
            "`{}` has the options {options:?}, not {expected_options:?}",
            given.name()
        ));
    } else {
        let expected_payloads = &expected.layout().options;
        for ((option, payload), (_, expected_payload)) in
            given.layout().options.iter().zip(expected_payloads)
        {
            if payload != expected_payload {
                problems.push(format!(
                    "`{}` option `{option}` carries {payload:?}, not {expected_payload:?}",
                    given.name()
                ));
            }
        }
    }
    (!problems.is_empty()).then(|| problems.join("; "))
}

struct Walk<'p> {
    program: &'p Program,
    function: &'p Function,
    in_use: Cell<usize>,
    most_in_use: Cell<usize>,
}

impl Walk<'_> {
    fn function(&self) -> Result<(), String> {
        if self.function.params > self.function.locals {
            return Err(format!(
                "{} parameters but only {} slots",
                self.function.params, self.function.locals
            ));
        }
        self.block(&self.function.body)?;
        if self.function.locals != self.most_in_use.get() {
            return Err(format!(
                "the frame has {} slots, but at most {} are in use at once",
                self.function.locals,
                self.most_in_use.get()
            ));
        }
        Ok(())
    }

    fn local(&self, local: LocalId) -> Result<(), String> {
        if local.0 < self.in_use.get() {
            Ok(())
        } else {
            Err(format!(
                "slot {} is used where only slots below {} hold values",
                local.0,
                self.in_use.get()
            ))
        }
    }

    fn bind(&self, local: LocalId) -> Result<(), String> {
        let next = self.in_use.get();
        if local.0 != next {
            return Err(format!(
                "a binding takes slot {}, but the next free slot is {next}",
                local.0
            ));
        }
        if next >= self.function.locals {
            return Err(format!(
                "a binding takes slot {next} of {}",
                self.function.locals
            ));
        }
        self.in_use.set(next + 1);
        self.most_in_use.set(self.most_in_use.get().max(next + 1));
        Ok(())
    }

    fn scoped(&self, work: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        let in_use = self.in_use.get();
        let outcome = work();
        self.in_use.set(in_use);
        outcome
    }

    fn frees_its_own(&self, what: &str, frees: &Range<usize>, start: usize) -> Result<(), String> {
        let own = start..self.in_use.get();
        let frees_nothing = frees.start == frees.end && frees.end <= self.function.locals;
        if *frees == own || own.is_empty() && frees_nothing {
            Ok(())
        } else {
            Err(format!(
                "{what} frees slots {frees:?}, but its own bindings are slots {own:?}"
            ))
        }
    }

    fn block(&self, block: &Block) -> Result<(), String> {
        self.scoped(|| {
            let start = self.in_use.get();
            deep(|| {
                block
                    .statements
                    .iter()
                    .try_for_each(|statement| self.statement(statement))
            })?;
            self.frees_its_own("a block", &block.locals, start)
        })
    }

    fn statement(&self, statement: &Stmt) -> Result<(), String> {
        match statement {
            Stmt::Let { local, value } => {
                self.expr(value)?;
                self.bind(*local)
            }
            Stmt::Assign { target, value } => {
                self.place(target)?;
                self.expr(value)
            }
            Stmt::Return { value, .. } => value.iter().try_for_each(|value| self.expr(value)),
            Stmt::If {
                arms, otherwise, ..
            } => {
                for (condition, body) in arms {
                    self.expr(condition)?;
                    self.block(body)?;
                }
                self.block(otherwise)
            }
            Stmt::While { condition, body } => {
                self.expr(condition)?;
                self.block(body)
            }
            Stmt::For { item, list, body } => {
                self.expr(list)?;
                self.scoped(|| {
                    self.bind(*item)?;
                    self.block(body)
                })
            }
            Stmt::Match { scrutinee, cases } => {
                self.expr(scrutinee)?;
                cases.iter().try_for_each(|case| {
                    self.scoped(|| {
                        let start = self.in_use.get();
                        case.pattern
                            .binds()
                            .try_for_each(|local| self.bind(local))?;
                        self.frees_its_own("a case", &case.locals, start)?;
                        self.block(&case.body)
                    })
                })
            }
            Stmt::Expr(expr) => self.expr(expr),
        }
    }

    fn place(&self, place: &Place) -> Result<(), String> {
        self.local(place.root)?;
        place.steps.iter().try_for_each(|step| match step {
            Step::Field(..) => Ok(()),
            Step::Index(index) => self.expr(index),
        })
    }

    fn expr(&self, expr: &Expr) -> Result<(), String> {
        deep(|| self.expr_kind(&expr.kind))
    }

    fn expr_kind(&self, kind: &ExprKind) -> Result<(), String> {
        match kind {
            ExprKind::Literal(_) | ExprKind::None => Ok(()),
            ExprKind::Local(local) => self.local(*local),
            ExprKind::Negate(_, operand)
            | ExprKind::Not(operand)
            | ExprKind::Try(operand)
            | ExprKind::Field {
                record: operand, ..
            }
            | ExprKind::Wrapped { value: operand, .. } => self.expr(operand),
            ExprKind::Binary { left, right, .. }
            | ExprKind::Index {
                list: left,
                index: right,
            } => {
                self.expr(left)?;
                self.expr(right)
            }
            ExprKind::Call { callee, args } => {
                if let Callee::Builtin(builtin) = callee
                    && args.len() != builtin.arity()
                {
                    return Err(format!(
                        "a call to {builtin:?} with {} arguments for {}",
                        args.len(),
                        builtin.arity()
                    ));
                }
                if let Callee::Function(id) = callee {
                    let callee = self.program.functions.get(id.0).ok_or_else(|| {
                        format!(
                            "a call to function {} of {}",
                            id.0,
                            self.program.functions.len()
                        )
                    })?;
                    if args.len() != callee.params {
                        return Err(format!(
                            "a call to `{}` with {} arguments for {} parameters",
                            callee.name,
                            args.len(),
                            callee.params
                        ));
                    }
                }
                args.iter().try_for_each(|arg| match arg {
                    Arg::Value(value) => self.expr(value),
                    Arg::Inout(place) => self.place(place),
                })
            }
            ExprKind::Record { shape, fields, .. } => {
                let mut seen = vec![false; shape.fields().len()];
                for (position, value) in fields {
                    match seen.get_mut(*position) {
                        Some(slot) if !*slot => *slot = true,
                        _ => {
                            return Err(format!(
                                "a `{}` literal sets field {position} of {} twice or out of range",
                                shape.name(),
                                shape.fields().len()
                            ));
                        }
                    }
                    self.expr(value)?;
                }
                if seen.iter().all(|set| *set) {
                    Ok(())
                } else {
                    Err(format!("a `{}` literal leaves a field unset", shape.name()))
                }
            }
            ExprKind::Variant {
                shape,
                option,
                values,
                ..
            } => {
                if *option >= shape.options().len() {
                    return Err(format!(
                        "option {option} of `{}`, which has {}",
                        shape.name(),
                        shape.options().len()
                    ));
                }
                values.iter().try_for_each(|value| self.expr(value))
            }
            ExprKind::List(items) => items.iter().try_for_each(|item| self.expr(item)),
        }
    }
}

impl Pattern {
    pub fn binds(&self) -> impl Iterator<Item = LocalId> + '_ {
        let (one, many): (Option<LocalId>, &[Option<LocalId>]) = match self {
            Pattern::Wrapped { bind, .. } => (*bind, &[]),
            Pattern::Variant { binds, .. } => (None, binds),
            _ => (None, &[]),
        };
        one.into_iter().chain(many.iter().flatten().copied())
    }
}
