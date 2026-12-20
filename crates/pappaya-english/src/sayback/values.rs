use pappaya_syntax::ast::{
    Arith, BinOp, Compare, Equality, Expr, ExprKind, Lit, Logic, UnOp, Wrapper,
};
use pappaya_syntax::deep;

use super::builtins::is_condition_builtin;
use super::speaker::Speaker;
use super::tree::{call_of, is_unit_lit, name_of};
use super::ty::{INT, LIST, STRING, Ty, is_named};
use super::words::{float_text, join, text_literal};

const POSITION_NOTE: &str = "(counting from 0)";
const STOPPING_NOTE: &str = "(stopping on failure)";
const REMAINDER_NOTE: &str = "(the remainder is dropped)";
const TIGHT: u8 = 5;
const AS_TEXT: u8 = 4;
const TIMES: u8 = 3;
const PLUS: u8 = 2;
const FOLLOWED: u8 = 1;

impl Speaker<'_> {
    pub(super) fn whole(&self, expr: &Expr) -> String {
        self.value(expr).0
    }

    pub(super) fn slot(&self, expr: &Expr) -> String {
        let text = self.whole(expr);
        if is_term_or_name(expr) {
            text
        } else {
            format!("({text})")
        }
    }

    fn operand(&self, expr: &Expr, parent: u8, right: bool) -> String {
        let (text, level) = self.value(expr);
        if level < parent || (level == parent && right) {
            format!("({text})")
        } else {
            text
        }
    }

    pub(super) fn lit_text(&self, lit: &Lit) -> String {
        match lit {
            Lit::Int(value) => value.to_string(),
            Lit::Float(value) => float_text(*value),
            Lit::Str(text) => text_literal(text),
            Lit::Bool(value) => value.to_string(),
            Lit::Unit => "nothing".to_string(),
        }
    }

    fn value(&self, expr: &Expr) -> (String, u8) {
        deep(|| self.compute_value(expr))
    }

    fn compute_value(&self, expr: &Expr) -> (String, u8) {
        let tight = |text: String| (text, TIGHT);
        match &expr.kind {
            ExprKind::Lit(lit) => tight(self.lit_text(lit)),
            ExprKind::Name(name) => tight(self.name_text(&name.text)),
            ExprKind::Constant(name) => tight(self.constant_text(&name.text)),
            ExprKind::Field { base, name } => tight(format!(
                "the {} of {}",
                self.an.say_value_name(&name.text),
                self.slot(base)
            )),
            ExprKind::Index { base, index } => tight(format!(
                "the item at position {} in {} {POSITION_NOTE}",
                self.slot(index),
                self.slot(base)
            )),
            ExprKind::List(items) if items.is_empty() => tight("an empty list".to_string()),
            ExprKind::List(items) => tight(format!("a list of {}", self.slots(items.iter()))),
            ExprKind::Record { name, fields } => tight(self.record_text(&name.text, fields)),
            ExprKind::Variant {
                choice,
                option,
                args,
            } => {
                let said = self.an.say_option(&choice.text, &option.text);
                if args.is_empty() {
                    tight(said)
                } else {
                    tight(format!("{said} with {}", self.slots(args.iter())))
                }
            }
            ExprKind::Wrapped { wrapper, value } => tight(match wrapper {
                Wrapper::Some => format!("some {}", self.slot(value)),
                Wrapper::Ok if is_unit_lit(value) => "success".to_string(),
                Wrapper::Ok => format!("success with {}", self.slot(value)),
                Wrapper::Err => format!("failure with {}", self.slot(value)),
            }),
            ExprKind::None => tight("no value".to_string()),
            ExprKind::Binary {
                op: BinOp::Arith(op),
                left,
                right,
            } => self.arith(expr, *op, left, right),
            ExprKind::Unary {
                op: UnOp::Neg,
                operand,
            } => tight(format!("the negative of {}", self.slot(operand))),
            _ if self.is_condition(expr) => tight(format!("whether {}", self.cond(expr))),
            ExprKind::Try(inner) => tight(match call_of(inner) {
                Some((callee, args)) if self.callable(callee) => {
                    format!(
                        "the result of {} {STOPPING_NOTE}",
                        self.call_text(callee, &args)
                    )
                }
                _ => format!("the success of {}", self.slot(inner)),
            }),
            ExprKind::Call { callee, args } => {
                let args: Vec<&Expr> = args.iter().map(|arg| &arg.value).collect();
                self.call_value(&callee.text, &args)
            }
            ExprKind::Binary { .. } | ExprKind::Unary { .. } => tight(self.cond(expr)),
        }
    }

    fn slots<'e>(&self, values: impl Iterator<Item = &'e Expr>) -> String {
        let slots: Vec<String> = values.map(|value| self.slot(value)).collect();
        join(&slots, "and")
    }

    fn name_text(&self, name: &str) -> String {
        if self.args_param == Some(name) {
            return "the arguments".to_string();
        }
        if name == "it" && self.is_adjective_fn() {
            return "it".to_string();
        }
        self.local(name)
    }

    fn constant_text(&self, name: &str) -> String {
        if self.an.defs.is_const(name) {
            format!("the {}", self.an.say_const(name))
        } else {
            self.local(name)
        }
    }

    fn record_text(&self, name: &str, fields: &[(pappaya_syntax::ast::Ident, Expr)]) -> String {
        let kind = self.an.kind(&Ty::plain(name));
        if fields.is_empty() {
            return format!("a new {kind}");
        }
        let declared: Vec<String> = self
            .an
            .defs
            .structs
            .get(name)
            .map(|def| {
                def.fields
                    .iter()
                    .map(|(field, _)| self.an.say_value_name(&field.text))
                    .collect()
            })
            .unwrap_or_default();
        let fields: Vec<String> = fields
            .iter()
            .map(|(field, value)| {
                let said = self.an.say_value_name(&field.text);
                let value = self.slot(value);
                let pair = format!("{said} {value}");
                let reads_two_ways = declared
                    .iter()
                    .any(|other| *other != said && pair.starts_with(&format!("{other} ")));
                if reads_two_ways {
                    format!("'{}' {value}", field.text)
                } else {
                    pair
                }
            })
            .collect();
        format!("a new {kind} with {}", join(&fields, "and"))
    }

    fn arith(&self, expr: &Expr, op: Arith, left: &Expr, right: &Expr) -> (String, u8) {
        let (level, word) = match op {
            Arith::Rem => {
                return (
                    format!(
                        "the remainder of {} divided by {}",
                        self.slot(left),
                        self.slot(right)
                    ),
                    TIGHT,
                );
            }
            Arith::Add if self.has_type(expr, STRING) => (FOLLOWED, "followed by"),
            Arith::Add => (PLUS, "plus"),
            Arith::Sub => (PLUS, "minus"),
            Arith::Mul => (TIMES, "times"),
            Arith::Div => (TIMES, "divided by"),
        };
        let whole = self
            .an
            .whole_division(expr)
            .unwrap_or_else(|| self.has_type(expr, INT));
        let note = if op == Arith::Div && whole {
            format!(" {REMAINDER_NOTE}")
        } else {
            String::new()
        };
        let text = format!(
            "{} {word} {}{note}",
            self.operand(left, level, false),
            self.operand(right, level, true)
        );
        (text, level)
    }

    fn call_value(&self, callee: &str, args: &[&Expr]) -> (String, u8) {
        let text = match (callee, args) {
            ("len", [value]) => {
                let what = if self.has_type(value, STRING) {
                    "characters"
                } else {
                    "items"
                };
                format!("the number of {what} in {}", self.slot(value))
            }
            ("to_string", [value]) => {
                let text = format!("{} as text", self.operand(value, AS_TEXT, false));
                return (text, AS_TEXT);
            }
            ("substring", [text, from, to]) => format!(
                "the part of {} from {} to {} ({} is not included)",
                self.slot(text),
                self.slot(from),
                self.slot(to),
                self.slot(to)
            ),
            ("parse_int", [text]) => format!("the number written in {}", self.slot(text)),
            ("read_line", _) => "the next line of the input".to_string(),
            ("read_all", _) => "the rest of the input".to_string(),
            ("read_file", [_, path]) => format!("the contents of the file {}", self.slot(path)),
            ("write_file", [_, path, value]) => format!(
                "the outcome of writing {} to the file {}",
                self.slot(value),
                self.slot(path)
            ),
            ("rename_file", [_, from, to]) if self.an.defs.function(callee).is_none() => format!(
                "the outcome of renaming the file {} to {}",
                self.slot(from),
                self.slot(to)
            ),
            ("print" | "write", [handle, value]) => format!(
                "the outcome of saying {}{}",
                self.slot(value),
                self.say_additions(callee, handle)
            ),
            _ if self.gives_result(callee) => {
                format!("the outcome of {}", self.call_text(callee, args))
            }
            _ => format!("the result of {}", self.call_text(callee, args)),
        };
        (text, TIGHT)
    }

    pub(super) fn is_condition(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Binary {
                op: BinOp::Logic(_) | BinOp::Equality(_) | BinOp::Compare(_),
                ..
            }
            | ExprKind::Unary { op: UnOp::Not, .. } => true,
            ExprKind::Call { callee, .. } => {
                is_condition_builtin(&callee.text) || self.an.is_adjective(&callee.text)
            }
            _ => false,
        }
    }

    fn side(&self, expr: &Expr) -> String {
        let text = self.whole(expr);
        if self.is_condition(expr) || matches!(expr.kind, ExprKind::List(_)) {
            format!("({text})")
        } else {
            text
        }
    }

    pub(super) fn cond(&self, expr: &Expr) -> String {
        deep(|| self.compute_cond(expr))
    }

    fn compute_cond(&self, expr: &Expr) -> String {
        match &expr.kind {
            ExprKind::Binary {
                op: BinOp::Logic(op),
                left,
                right,
            } => self.logic(*op, left, right),
            ExprKind::Unary {
                op: UnOp::Not,
                operand,
            } => self.negation(operand),
            ExprKind::Binary {
                op: BinOp::Equality(op),
                left,
                right,
            } => self.equality(*op, left, right),
            ExprKind::Binary {
                op: BinOp::Compare(op),
                left,
                right,
            } => self.comparison(*op, left, right),
            _ => self
                .call_condition(expr, false)
                .unwrap_or_else(|| format!("{} is true", self.side(expr))),
        }
    }

    fn logic(&self, op: Logic, left: &Expr, right: &Expr) -> String {
        let is_logic = |expr: &Expr, wanted: Option<Logic>| {
            matches!(&expr.kind, ExprKind::Binary { op: BinOp::Logic(found), .. }
                if wanted.is_none_or(|wanted| *found == wanted))
        };
        let other = match op {
            Logic::And => Logic::Or,
            Logic::Or => Logic::And,
        };
        let mut left_text = self.cond(left);
        let mut right_text = self.cond(right);
        if is_logic(left, Some(other)) {
            left_text = format!("({left_text})");
        }
        if is_logic(right, None) {
            right_text = format!("({right_text})");
        }
        format!("{left_text} {} {right_text}", op.symbol())
    }

    fn negation(&self, operand: &Expr) -> String {
        if let Some(text) = self.call_condition(operand, true) {
            return text;
        }
        if self.is_condition(operand) {
            format!("({}) is false", self.cond(operand))
        } else {
            format!("{} is false", self.side(operand))
        }
    }

    fn call_condition(&self, expr: &Expr, negated: bool) -> Option<String> {
        let (callee, args) = call_of(expr)?;
        let not = if negated { " not" } else { "" };
        match (callee, args.as_slice()) {
            (adjective, [value]) if self.an.is_adjective(adjective) => Some(format!(
                "{} is{not} {}",
                self.side(value),
                self.an.adjective(adjective).unwrap_or_default()
            )),
            ("contains", [whole, part]) => {
                let verb = if negated {
                    "does not contain"
                } else {
                    "contains"
                };
                Some(format!("{} {verb} {}", self.side(whole), self.side(part)))
            }
            ("starts_with", [whole, part]) => {
                let verb = if negated {
                    "does not start with"
                } else {
                    "starts with"
                };
                Some(format!("{} {verb} {}", self.side(whole), self.side(part)))
            }
            ("is_digit", [value]) => Some(format!("{} is{not} a digit", self.side(value))),
            _ => None,
        }
    }

    fn equality(&self, op: Equality, left: &Expr, right: &Expr) -> String {
        let left_text = self.side(left);
        let right_text = self.side(right);
        if op == Equality::Eq && matches!(right.kind, ExprKind::Lit(Lit::Bool(_))) {
            return format!("{left_text} is exactly {right_text}");
        }
        let verb = if is_named(self.an.type_of(left), LIST) {
            "are"
        } else {
            "is"
        };
        let not = if op == Equality::Ne { " not" } else { "" };
        format!("{left_text} {verb}{not} {right_text}")
    }

    fn comparison(&self, op: Compare, left: &Expr, right: &Expr) -> String {
        let left_text = self.side(left);
        let right_text = self.side(right);
        let (phrase, included) = match op {
            Compare::Gt => ("more than", false),
            Compare::Lt => ("less than", false),
            Compare::Ge => ("at least", true),
            Compare::Le => ("at most", true),
        };
        let note = if included {
            "is included"
        } else {
            "is not included"
        };
        format!("{left_text} is {phrase} {right_text} ({right_text} {note})")
    }
}

fn is_term_or_name(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Lit(lit) => !matches!(lit, Lit::Unit),
        ExprKind::Variant { args, .. } => args.is_empty(),
        _ => name_of(expr).is_some(),
    }
}
