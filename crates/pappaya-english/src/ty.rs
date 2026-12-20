use std::collections::HashMap;

use pappaya_diag::Span;
use pappaya_syntax::ast::{Ident, TypeExpr};

use crate::ir::KindIr;

pub type KindWords = HashMap<String, Vec<String>>;

#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    Int,
    Float,
    Str,
    Bool,
    Unit,
    IoError,
    Named(String),
    List(Box<Ty>),
    Opt(Box<Ty>),
    Res(Box<Ty>, Box<Ty>),
    Unknown,
}

impl Ty {
    pub fn of_kind(kind: &KindIr) -> Ty {
        match kind {
            KindIr::Number => Ty::Int,
            KindIr::Decimal => Ty::Float,
            KindIr::Text => Ty::Str,
            KindIr::Bool => Ty::Bool,
            KindIr::Nothing => Ty::Unit,
            KindIr::IoError => Ty::IoError,
            KindIr::Defined(name) => Ty::Named(name.clone()),
            KindIr::List(inner) => Ty::List(Box::new(Ty::of_kind(inner))),
            KindIr::Optional(inner) => Ty::Opt(Box::new(Ty::of_kind(inner))),
            KindIr::Result(ok, err) => {
                Ty::Res(Box::new(Ty::of_kind(ok)), Box::new(Ty::of_kind(err)))
            }
        }
    }

    pub fn said(&self) -> String {
        match self {
            Ty::Int => "a number".to_string(),
            Ty::Float => "a decimal".to_string(),
            Ty::Str => "text".to_string(),
            Ty::Bool => "true or false".to_string(),
            Ty::IoError => "an io error".to_string(),
            Ty::List(_) => "a list".to_string(),
            Ty::Opt(_) => "an optional value".to_string(),
            Ty::Res(..) => "an outcome that can fail".to_string(),
            _ => "a value of another kind".to_string(),
        }
    }

    pub fn kind_said(&self, words: &KindWords) -> String {
        match self {
            Ty::Int => "number".to_string(),
            Ty::Float => "decimal".to_string(),
            Ty::Str => "text".to_string(),
            Ty::Bool => "true or false".to_string(),
            Ty::Unit => "nothing".to_string(),
            Ty::IoError => "io error".to_string(),
            Ty::Named(name) => words
                .get(name)
                .map_or_else(|| format!("'{name}'"), |w| w.join(" ")),
            Ty::List(item) => format!("list of {}", item.plural_said(words)),
            Ty::Opt(inner) => format!("optional {}", inner.inner_said(words)),
            Ty::Res(ok, err) => format!(
                "{} or failure of {}",
                ok.inner_said(words),
                err.inner_said(words)
            ),
            Ty::Unknown => "value".to_string(),
        }
    }

    pub fn plural_said(&self, words: &KindWords) -> String {
        match self {
            Ty::Int => "numbers".to_string(),
            Ty::Float => "decimals".to_string(),
            Ty::Str => "texts".to_string(),
            Ty::Bool => "true or false values".to_string(),
            Ty::Unit => "nothing values".to_string(),
            Ty::IoError => "io errors".to_string(),
            Ty::Named(name) => words.get(name).map_or_else(
                || format!("'{name}' values"),
                |w| crate::names::plural(w).join(" "),
            ),
            Ty::List(item) => format!("lists of {}", item.plural_said(words)),
            Ty::Opt(inner) => format!("optional {}", inner.plural_said(words)),
            Ty::Res(..) => format!("({})", self.kind_said(words)),
            Ty::Unknown => "values".to_string(),
        }
    }

    fn inner_said(&self, words: &KindWords) -> String {
        match self {
            Ty::Res(..) => format!("({})", self.kind_said(words)),
            _ => self.kind_said(words),
        }
    }

    pub fn same(&self, other: &Ty) -> bool {
        match (self, other) {
            (Ty::Unknown, _) | (_, Ty::Unknown) => true,
            (Ty::List(a), Ty::List(b)) | (Ty::Opt(a), Ty::Opt(b)) => a.same(b),
            (Ty::Res(a, e), Ty::Res(b, f)) => a.same(b) && e.same(f),
            _ => self == other,
        }
    }

    pub fn known(&self) -> bool {
        !matches!(self, Ty::Unknown)
    }

    pub fn complete(&self) -> bool {
        match self {
            Ty::Unknown => false,
            Ty::List(inner) | Ty::Opt(inner) => inner.complete(),
            Ty::Res(ok, err) => ok.complete() && err.complete(),
            _ => true,
        }
    }

    pub fn item(&self) -> Ty {
        match self {
            Ty::List(inner) => (**inner).clone(),
            _ => Ty::Unknown,
        }
    }

    pub fn failure(&self) -> Option<&Ty> {
        match self {
            Ty::Res(_, err) => Some(err),
            _ => None,
        }
    }

    pub fn success(&self) -> Ty {
        match self {
            Ty::Res(ok, _) => (**ok).clone(),
            _ => Ty::Unknown,
        }
    }

    pub fn merge(self, other: Ty) -> Ty {
        match (self, other) {
            (Ty::Unknown, other) => other,
            (Ty::List(a), Ty::List(b)) => Ty::List(Box::new(a.merge(*b))),
            (Ty::Opt(a), Ty::Opt(b)) => Ty::Opt(Box::new(a.merge(*b))),
            (Ty::Res(a, e), Ty::Res(b, f)) => Ty::Res(Box::new(a.merge(*b)), Box::new(e.merge(*f))),
            (known, _) => known,
        }
    }

    pub fn strict_text(&self) -> String {
        let written = self.written(Span::default());
        type_text(&written)
    }

    pub fn written(&self, span: Span) -> TypeExpr {
        let named = |name: &str, args: Vec<TypeExpr>| TypeExpr {
            name: Ident {
                text: name.to_string(),
                span,
            },
            args,
            span,
        };
        match self {
            Ty::Int => named("Int", Vec::new()),
            Ty::Float => named("Float", Vec::new()),
            Ty::Str => named("String", Vec::new()),
            Ty::Bool => named("Bool", Vec::new()),
            Ty::Unit | Ty::Unknown => named("Unit", Vec::new()),
            Ty::IoError => named("IoError", Vec::new()),
            Ty::Named(name) => named(name, Vec::new()),
            Ty::List(inner) => named("List", vec![inner.written(span)]),
            Ty::Opt(inner) => named("Option", vec![inner.written(span)]),
            Ty::Res(ok, err) => named("Result", vec![ok.written(span), err.written(span)]),
        }
    }
}

fn type_text(written: &TypeExpr) -> String {
    if written.args.is_empty() {
        return written.name.text.clone();
    }
    let args: Vec<String> = written.args.iter().map(type_text).collect();
    format!("{}[{}]", written.name.text, args.join(", "))
}
