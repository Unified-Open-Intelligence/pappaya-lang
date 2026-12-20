use pappaya_check::resolved::Lit;
use pappaya_diag::Span;

use crate::types::RUNTIME;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Prec {
    Or,
    And,
    Compare,
    Sum,
    Product,
    Unary,
    Atom,
}

impl Prec {
    pub fn above(self) -> Prec {
        match self {
            Prec::Or => Prec::And,
            Prec::And => Prec::Compare,
            Prec::Compare => Prec::Sum,
            Prec::Sum => Prec::Product,
            Prec::Product => Prec::Unary,
            Prec::Unary | Prec::Atom => Prec::Atom,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    pub text: String,
    pub prec: Prec,
    bare_record: bool,
}

impl Code {
    pub fn atom(text: impl Into<String>) -> Code {
        Code::new(text, Prec::Atom)
    }

    pub fn new(text: impl Into<String>, prec: Prec) -> Code {
        Code {
            text: text.into(),
            prec,
            bare_record: false,
        }
    }

    pub fn record_literal(text: impl Into<String>) -> Code {
        Code {
            bare_record: true,
            ..Code::atom(text)
        }
    }

    fn keeps_record_bare(&self, prec: Prec) -> bool {
        self.bare_record && self.prec >= prec
    }

    pub fn prefixed(symbol: &str, operand: &Code) -> Code {
        Code {
            bare_record: operand.keeps_record_bare(Prec::Unary),
            ..Code::new(
                format!("{symbol}{}", operand.at_least(Prec::Unary)),
                Prec::Unary,
            )
        }
    }

    pub fn suffixed(&self, suffix: &str) -> Code {
        Code {
            bare_record: self.keeps_record_bare(Prec::Atom),
            ..Code::atom(format!("{}{suffix}", self.at_least(Prec::Atom)))
        }
    }

    pub fn in_head(&self) -> String {
        if self.bare_record {
            format!("({})", self.text)
        } else {
            self.text.clone()
        }
    }

    pub fn at_least(&self, prec: Prec) -> String {
        if self.prec >= prec {
            self.text.clone()
        } else {
            format!("({})", self.text)
        }
    }

    pub fn borrowed(&self) -> String {
        format!("&{}", self.at_least(Prec::Unary))
    }

    pub fn borrowed_mut(&self) -> String {
        format!("&mut {}", self.at_least(Prec::Unary))
    }

    pub fn dereferenced(&self) -> Code {
        Code::prefixed("*", self)
    }

    pub fn infix(left: &Code, symbol: &str, right: &Code, prec: Prec) -> Code {
        let right_prec = prec.above();
        let left_prec = if prec == Prec::Compare {
            prec.above()
        } else {
            prec
        };
        Code {
            bare_record: left.keeps_record_bare(left_prec) || right.keeps_record_bare(right_prec),
            ..Code::new(
                format!(
                    "{} {symbol} {}",
                    left.at_least(left_prec),
                    right.at_least(right_prec)
                ),
                prec,
            )
        }
    }
}

pub fn site(span: Span) -> String {
    let place = format!(
        "{}, {}, {}, {}",
        span.line, span.col, span.end_line, span.end_col
    );
    match span.sentence {
        Some(sentence) => {
            format!("{RUNTIME}::sentence_site({place}, ::core::num::NonZeroU32::new({sentence}))")
        }
        None => format!("{RUNTIME}::site({place})"),
    }
}

pub fn string_literal(text: &str) -> String {
    format!("{text:?}")
}

pub fn literal(literal: &Lit) -> Code {
    match literal {
        Lit::Int(n) if *n == i64::MIN => Code::atom("i64::MIN"),
        Lit::Int(n) if *n < 0 => Code::new(format!("{n}_i64"), Prec::Unary),
        Lit::Int(n) => Code::atom(format!("{n}_i64")),
        Lit::Float(x) => {
            let text = format!("{x:?}_f64");
            if text.starts_with('-') {
                Code::new(text, Prec::Unary)
            } else {
                Code::atom(text)
            }
        }
        Lit::Bool(b) => Code::atom(b.to_string()),
        Lit::Str(s) => Code::atom(format!("String::from({})", string_literal(s))),
        Lit::Unit => Code::atom("()"),
    }
}

pub fn pattern_literal(literal: &Lit) -> String {
    match literal {
        Lit::Int(n) if *n == i64::MIN => "i64::MIN".into(),
        Lit::Int(n) => format!("{n}_i64"),
        Lit::Float(x) => format!("{x:?}_f64"),
        Lit::Bool(b) => b.to_string(),
        Lit::Str(s) => string_literal(s),
        Lit::Unit => "()".into(),
    }
}
