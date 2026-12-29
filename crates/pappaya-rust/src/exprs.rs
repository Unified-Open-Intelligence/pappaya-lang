use pappaya_check::resolved::{
    Arg, Builtin, Callee, Declared, Equality, Expr, ExprKind, FloatArith, Handle, LocalId, Logic,
    Mode, Number, Operation, Place, Step, Ty, Wrapper,
};

use crate::body::Body;
use crate::code::{Code, Prec, literal, site};
use crate::names::rust_name;
use crate::types::{BOX, Definition, RUNTIME as RT, Types};
use crate::usage::changes_something;

pub struct IndexTemp {
    name: String,
    pub line: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Owned,
    Shared,
    Exclusive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pass {
    Value,
    Borrowed,
    Changed,
}

fn builtin(builtin: Builtin) -> (&'static str, &'static [Pass]) {
    use Pass::{Borrowed as B, Changed as C, Value as V};
    match builtin {
        Builtin::TextLength => ("text_length", &[B]),
        Builtin::ListLength => ("list_length", &[B]),
        Builtin::Chars => ("chars", &[B]),
        Builtin::SplitWords => ("split_words", &[B]),
        Builtin::Split => ("split", &[B, B]),
        Builtin::Join => ("join", &[B, B]),
        Builtin::Contains => ("contains", &[B, B]),
        Builtin::StartsWith => ("starts_with", &[B, B]),
        Builtin::Substring => ("substring", &[B, V, V]),
        Builtin::ToLower => ("to_lower", &[B]),
        Builtin::Trim => ("trim", &[B]),
        Builtin::IsDigit => ("is_digit", &[B]),
        Builtin::ParseInt => ("parse_int", &[B]),
        Builtin::ToString => ("to_string", &[V]),
        Builtin::Push => ("push", &[C, V]),
        Builtin::Get => ("get", &[B, V]),
        Builtin::CheckedAdd => ("checked_add", &[V, V]),
        Builtin::CheckedSub => ("checked_sub", &[V, V]),
        Builtin::CheckedMul => ("checked_mul", &[V, V]),
        Builtin::Min => ("min", &[V, V]),
        Builtin::Max => ("max", &[V, V]),
        Builtin::Abs => ("abs", &[V]),
        Builtin::Clamp => ("clamp", &[V, V, V]),
        Builtin::ReadLine => ("read_line", &[V]),
        Builtin::ReadAll => ("read_all", &[V]),
        Builtin::Print => ("print", &[V, B]),
        Builtin::Write => ("write", &[V, B]),
        Builtin::ReadFile => ("read_file", &[V, B]),
        Builtin::WriteFile => ("write_file", &[V, B, B]),
        Builtin::RenameFile => ("rename_file", &[V, B, B]),
    }
}

fn integer_function(op: pappaya_check::resolved::Arith) -> &'static str {
    use pappaya_check::resolved::Arith;
    match op {
        Arith::Add => "add",
        Arith::Sub => "sub",
        Arith::Mul => "mul",
        Arith::Div => "div",
        Arith::Rem => "rem",
    }
}

fn float_symbol(op: FloatArith) -> (&'static str, Prec) {
    match op {
        FloatArith::Add => ("+", Prec::Sum),
        FloatArith::Sub => ("-", Prec::Sum),
        FloatArith::Mul => ("*", Prec::Product),
        FloatArith::Div => ("/", Prec::Product),
    }
}

fn compare_symbol(compare: pappaya_check::resolved::Compare) -> &'static str {
    use pappaya_check::resolved::Compare;
    match compare {
        Compare::Lt => "<",
        Compare::Le => "<=",
        Compare::Gt => ">",
        Compare::Ge => ">=",
    }
}

impl Body<'_, '_> {
    pub fn value(&self, expr: &Expr) -> Code {
        if matches!(expr.kind, ExprKind::Field { .. } | ExprKind::Index { .. })
            && let Some(place) = self.place(expr)
        {
            return self.read(&place, self.flow.ty(expr));
        }
        match &expr.kind {
            ExprKind::Literal(lit) => literal(lit),
            ExprKind::Local(local) => {
                let place = self.local_place(*local);
                if self.moves.moves(expr) {
                    place
                } else {
                    self.read(&place, self.flow.ty(expr))
                }
            }
            ExprKind::Negate(Number::Int, inner) => Code::atom(format!(
                "{RT}::neg({}, {})",
                self.value(inner).text,
                site(expr.span)
            )),
            ExprKind::Negate(Number::Float, inner) => {
                let negated = self.value(inner);
                if negated.prec == Prec::Unary {
                    Code::new(format!("-({})", negated.text), Prec::Unary)
                } else {
                    Code::prefixed("-", &negated)
                }
            }
            ExprKind::Not(inner) => Code::prefixed("!", &self.value(inner)),
            ExprKind::Binary {
                operation,
                left,
                right,
            } => self.binary(*operation, left, right, expr),
            ExprKind::Field {
                record,
                declared,
                field,
            } => {
                let base = self.value(record);
                self.field_of(&base, declared, *field)
            }
            ExprKind::Index { list, index } => Code::atom(format!(
                "{RT}::take_item({}, {}, {})",
                self.value(list).text,
                self.value(index).text,
                site(index.span)
            )),
            ExprKind::Try(inner) => {
                let tried = self.value(inner).in_head();
                Code::atom(format!(
                    "match {tried} {{ Ok(v_) => v_, Err(e_) => return Err(e_) }}"
                ))
            }
            ExprKind::Call { callee, args } => self.call(*callee, args, expr),
            ExprKind::Record {
                declared, fields, ..
            } => self.record(declared, fields),
            ExprKind::None => match self.flow.ty(expr) {
                ty @ Ty::Option(_) => Code::atom(format!("{}::None", self.types.path(ty))),
                _ => Code::atom("None"),
            },
            ExprKind::Wrapped { wrapper, value } => {
                let carried = self.value(value).text;
                match (wrapper, self.flow.ty(expr)) {
                    (Wrapper::Some, _) => Code::atom(format!("Some({carried})")),
                    (_, ty @ Ty::Result(..)) => Code::atom(format!(
                        "{}::{}({carried})",
                        self.types.path(ty),
                        wrapper.name()
                    )),
                    _ => Code::atom(format!("{}({carried})", wrapper.name())),
                }
            }
            ExprKind::Variant {
                declared,
                option,
                values,
                ..
            } => self.variant(declared, *option, values),
            ExprKind::List(items) if items.is_empty() => match self.flow.ty(expr) {
                ty @ Ty::List(_) => Code::atom(format!("{}::new()", self.types.path(ty))),
                _ => Code::atom(format!("{RT}::List::new()")),
            },
            ExprKind::List(items) => {
                let items: Vec<String> = items.iter().map(|item| self.value(item).text).collect();
                Code::atom(format!(
                    "{RT}::List::from(::std::vec![{}])",
                    items.join(", ")
                ))
            }
        }
    }

    pub fn read(&self, place: &Code, ty: &Ty) -> Code {
        if Types::is_copy(ty) {
            place.clone()
        } else {
            Code::atom(format!("{}.clone()", place.at_least(Prec::Atom)))
        }
    }

    pub fn local_place(&self, local: LocalId) -> Code {
        let slot = &self.locals[local.0];
        match slot.access {
            Access::Owned => Code::atom(slot.name.clone()),
            Access::Shared | Access::Exclusive => Code::atom(slot.name.clone()).dereferenced(),
        }
    }

    fn field_name(&self, declared: &Declared, field: usize) -> (String, bool) {
        let record = self.types.program().record(declared);
        (
            rust_name(&record.fields[field]),
            self.types
                .is_boxed(Definition::Record(declared.position()), 0, field),
        )
    }

    fn field_of(&self, base: &Code, declared: &Declared, field: usize) -> Code {
        let (name, boxed) = self.field_name(declared, field);
        let reached = base.suffixed(&format!(".{name}"));
        if boxed {
            reached.dereferenced()
        } else {
            reached
        }
    }

    pub fn place(&self, expr: &Expr) -> Option<Code> {
        match &expr.kind {
            ExprKind::Local(local) => Some(self.local_place(*local)),
            ExprKind::Field {
                record,
                declared,
                field,
            } => {
                let base = self.place(record)?;
                Some(self.field_of(&base, declared, *field))
            }
            ExprKind::Index { list, index } if !changes_something(index) => {
                let base = self.place(list)?;
                Some(
                    Code::atom(format!(
                        "{RT}::item({}, {}, {})",
                        base.borrowed(),
                        self.value(index).text,
                        site(index.span)
                    ))
                    .dereferenced(),
                )
            }
            _ => None,
        }
    }

    pub fn place_steps(&self, place: &Place, indexes: &[IndexTemp], exclusive: bool) -> Code {
        self.reach(place.root, &place.steps, indexes, exclusive)
    }

    fn reach(&self, root: LocalId, steps: &[Step], indexes: &[IndexTemp], exclusive: bool) -> Code {
        let mut reached = self.local_place(root);
        let mut temps = indexes.iter();
        for step in steps {
            match step {
                Step::Field(declared, field) => {
                    reached = self.field_of(&reached, declared, *field);
                }
                Step::Index(index) => {
                    let position = temps
                        .next()
                        .map_or_else(|| self.value(index).text, |temp| temp.name.clone());
                    let (function, borrowed) = if exclusive {
                        ("item_mut", reached.borrowed_mut())
                    } else {
                        ("item", reached.borrowed())
                    };
                    reached = Code::atom(format!(
                        "{RT}::{function}({borrowed}, {position}, {})",
                        site(index.span)
                    ))
                    .dereferenced();
                }
            }
        }
        reached
    }

    fn operand(&self, expr: &Expr, later: bool) -> Code {
        if Types::is_copy(self.flow.ty(expr)) || later {
            return self.value(expr);
        }
        self.place(expr).unwrap_or_else(|| self.value(expr))
    }

    fn borrowed(&self, expr: &Expr, later: bool) -> String {
        match self.place(expr) {
            Some(place) if !later => place.borrowed(),
            _ => self.value(expr).borrowed(),
        }
    }

    fn binary(&self, operation: Operation, left: &Expr, right: &Expr, expr: &Expr) -> Code {
        let later = changes_something(right);
        match operation {
            Operation::Logic(logic) => {
                let (symbol, prec) = match logic {
                    Logic::And => ("&&", Prec::And),
                    Logic::Or => ("||", Prec::Or),
                };
                Code::infix(&self.value(left), symbol, &self.value(right), prec)
            }
            Operation::Equality(equality) => {
                let (left, right) = (self.operand(left, later), self.operand(right, false));
                let symbol = match equality {
                    Equality::Eq => "==",
                    Equality::Ne => "!=",
                };
                Code::infix(&left, symbol, &right, Prec::Compare)
            }
            Operation::Compare(compare, _) => Code::infix(
                &self.operand(left, later),
                compare_symbol(compare),
                &self.operand(right, false),
                Prec::Compare,
            ),
            Operation::IntArith(op) => Code::atom(format!(
                "{RT}::{}({}, {}, {})",
                integer_function(op),
                self.value(left).text,
                self.value(right).text,
                site(expr.span)
            )),
            Operation::FloatArith(op) => {
                let (symbol, prec) = float_symbol(op);
                Code::infix(&self.value(left), symbol, &self.value(right), prec)
            }
            Operation::Concat => Code::atom(format!(
                "{RT}::concat({}, {})",
                self.borrowed(left, later),
                self.borrowed(right, false)
            )),
        }
    }

    fn argument(&self, arg: &Arg, pass: Pass, later: bool) -> String {
        match (arg, pass) {
            (Arg::Inout(place), _) => self.changed_place(place),
            (Arg::Value(value), Pass::Borrowed) if !Types::is_copy(self.flow.ty(value)) => {
                self.borrowed(value, later)
            }
            (Arg::Value(value), _) => self.value(value).text,
        }
    }

    pub fn index_temps(&self, place: &Place) -> Vec<IndexTemp> {
        let mut temps: Vec<IndexTemp> = Vec::new();
        for (position, step) in place.steps.iter().enumerate() {
            let Step::Index(index) = step else {
                continue;
            };
            let name = format!("i{}_", temps.len());
            let value = format!("let {name}: i64 = {};", self.value(index).text);
            let line = if temps.is_empty() || cannot_abort(index) {
                value
            } else {
                let checked = self.reach(place.root, &place.steps[..position], &temps, false);
                format!("let _ = {}; {value}", checked.borrowed())
            };
            temps.push(IndexTemp { name, line });
        }
        temps
    }

    fn changed_place(&self, place: &Place) -> String {
        let temps = self.index_temps(place);
        let reached = self.place_steps(place, &temps, true).borrowed_mut();
        if temps.is_empty() {
            return reached;
        }
        let lines: Vec<&str> = temps.iter().map(|temp| temp.line.as_str()).collect();
        format!("{{ {} {reached} }}", lines.join(" "))
    }

    fn arguments(&self, args: &[Arg], passes: &[Pass]) -> Vec<String> {
        args.iter()
            .zip(passes)
            .enumerate()
            .map(|(position, (arg, pass))| {
                let later = args[position + 1..].iter().any(changes_through);
                self.argument(arg, *pass, later)
            })
            .collect()
    }

    fn call(&self, callee: Callee, args: &[Arg], expr: &Expr) -> Code {
        match callee {
            Callee::Function(id) => {
                let function = self.types.program().function(id);
                let passes: Vec<Pass> = function
                    .modes
                    .iter()
                    .map(|mode| match mode {
                        Mode::Read => Pass::Borrowed,
                        Mode::Inout => Pass::Changed,
                        Mode::Sink => Pass::Value,
                    })
                    .collect();
                let mut given = self.arguments(args, &passes);
                given.push(format!("cx_.entered({})", site(expr.span)));
                Code::atom(format!(
                    "crate::{}({})",
                    rust_name(&function.name),
                    given.join(", ")
                ))
            }
            Callee::Builtin(which) => {
                if matches!(which, Builtin::Print)
                    && let [Arg::Value(output), Arg::Value(text)] = args
                    && output.ty == Ty::Handle(Handle::Stdout)
                    && let ExprKind::Call {
                        callee: Callee::Builtin(Builtin::ToString),
                        args: conversion,
                    } = &text.kind
                    && let [Arg::Value(number)] = conversion.as_slice()
                {
                    return Code::atom(format!(
                        "{RT}::print_int({}, {}, {}, {}, &mut cx_)",
                        self.value(output).text,
                        self.value(number).text,
                        site(text.span),
                        site(expr.span),
                    ));
                }
                let (name, passes) = builtin(which);
                let mut given = self.arguments(args, passes);
                given.push(site(expr.span));
                given.push("&mut cx_".into());
                Code::atom(format!("{RT}::{name}({})", given.join(", ")))
            }
        }
    }

    fn record(&self, declared: &Declared, fields: &[(usize, Expr)]) -> Code {
        let given: Vec<String> = fields
            .iter()
            .map(|(field, value)| {
                let (name, boxed) = self.field_name(declared, *field);
                let carried = self.value(value).text;
                if boxed {
                    format!("{name}: {BOX}::new({carried})")
                } else {
                    format!("{name}: {carried}")
                }
            })
            .collect();
        let name = self.types.record_name(declared);
        if given.is_empty() {
            Code::record_literal(format!("{name} {{}}"))
        } else {
            Code::record_literal(format!("{name} {{ {} }}", given.join(", ")))
        }
    }

    fn variant(&self, declared: &Declared, option: usize, values: &[Expr]) -> Code {
        let choice = self.types.program().choice(declared);
        let rust_path = format!(
            "{}::{}",
            self.types.choice_name(declared),
            rust_name(&choice.options[option])
        );
        if values.is_empty() {
            return Code::atom(rust_path);
        }
        let carried: Vec<String> = values
            .iter()
            .enumerate()
            .map(|(position, value)| {
                let text = self.value(value).text;
                if self
                    .types
                    .is_boxed(Definition::Choice(declared.position()), option, position)
                {
                    format!("{BOX}::new({text})")
                } else {
                    text
                }
            })
            .collect();
        Code::atom(format!("{rust_path}({})", carried.join(", ")))
    }
}

fn cannot_abort(index: &Expr) -> bool {
    matches!(index.kind, ExprKind::Literal(_) | ExprKind::Local(_))
}

fn changes_through(arg: &Arg) -> bool {
    match arg {
        Arg::Value(value) => changes_something(value),
        Arg::Inout(place) => place.steps.iter().any(|step| match step {
            Step::Index(index) => changes_something(index),
            Step::Field(..) => false,
        }),
    }
}
