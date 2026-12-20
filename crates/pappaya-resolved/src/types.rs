use std::fmt;

use pappaya_diag::Span;
use pappaya_syntax::ast::Lit;

use crate::Handle;

#[derive(Debug, Clone, PartialEq)]
pub struct Declared {
    pub(crate) position: usize,
    name: String,
}

impl Declared {
    pub fn new(position: usize, name: &str) -> Declared {
        Declared {
            position,
            name: name.to_string(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn position(&self) -> usize {
        self.position
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub name: String,
    pub span: Option<Span>,
    pub fields: Vec<String>,
    pub types: Vec<Ty>,
}

impl Record {
    pub fn field(&self, name: &str) -> Option<(usize, &Ty)> {
        let position = self.fields.iter().position(|field| field == name)?;
        Some((position, &self.types[position]))
    }

    pub fn fields(&self) -> impl Iterator<Item = (&str, &Ty)> {
        self.fields.iter().map(String::as_str).zip(&self.types)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub name: String,
    pub span: Option<Span>,
    pub options: Vec<String>,
    pub payloads: Vec<Vec<Ty>>,
}

impl Choice {
    pub fn option(&self, name: &str) -> Option<(usize, &[Ty])> {
        let position = self.options.iter().position(|option| option == name)?;
        Some((position, &self.payloads[position]))
    }

    pub fn nameable_options(&self) -> impl Iterator<Item = (usize, &str)> {
        self.options
            .iter()
            .enumerate()
            .filter(|(position, name)| self.option(name).map(|(found, _)| found) == Some(*position))
            .map(|(position, name)| (position, name.as_str()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    Int,
    Float,
    Bool,
    Str,
    Unit,
    List(Box<Ty>),
    Option(Box<Ty>),
    Result(Box<Ty>, Box<Ty>),
    Record(Declared),
    Choice(Declared),
    Handle(Handle),
    Hole,
    Unknown,
}

impl Ty {
    pub fn of_literal(literal: &Lit) -> Ty {
        match literal {
            Lit::Int(_) => Ty::Int,
            Lit::Float(_) => Ty::Float,
            Lit::Bool(_) => Ty::Bool,
            Lit::Str(_) => Ty::Str,
            Lit::Unit => Ty::Unit,
        }
    }

    pub fn list(item: Ty) -> Ty {
        Ty::List(Box::new(item))
    }

    pub fn option(value: Ty) -> Ty {
        Ty::Option(Box::new(value))
    }

    pub fn result(ok: Ty, err: Ty) -> Ty {
        Ty::Result(Box::new(ok), Box::new(err))
    }

    pub fn is_unknown(&self) -> bool {
        matches!(self, Ty::Hole | Ty::Unknown)
    }

    pub fn has_failed_part(&self) -> bool {
        match self {
            Ty::Unknown => true,
            Ty::List(inner) | Ty::Option(inner) => inner.has_failed_part(),
            Ty::Result(ok, err) => ok.has_failed_part() || err.has_failed_part(),
            _ => false,
        }
    }

    pub fn has_holes(&self) -> bool {
        match self {
            Ty::Hole => true,
            Ty::List(inner) | Ty::Option(inner) => inner.has_holes(),
            Ty::Result(ok, err) => ok.has_holes() || err.has_holes(),
            _ => false,
        }
    }

    pub fn fill(&self, known: &Ty) -> Ty {
        match (self, known) {
            (partial, Ty::Unknown) => partial.with_holes_as(&Ty::Unknown),
            (Ty::Hole, known) => known.clone(),
            (Ty::List(item), Ty::List(known)) => Ty::list(item.fill(known)),
            (Ty::Option(value), Ty::Option(known)) => Ty::option(value.fill(known)),
            (Ty::Result(ok, err), Ty::Result(known_ok, known_err)) => {
                Ty::result(ok.fill(known_ok), err.fill(known_err))
            }
            (partial, _) => partial.clone(),
        }
    }

    pub fn with_holes_as(&self, filler: &Ty) -> Ty {
        match self {
            Ty::Hole | Ty::Unknown => filler.clone(),
            Ty::List(item) => Ty::list(item.with_holes_as(filler)),
            Ty::Option(value) => Ty::option(value.with_holes_as(filler)),
            Ty::Result(ok, err) => Ty::result(ok.with_holes_as(filler), err.with_holes_as(filler)),
            known => known.clone(),
        }
    }

    pub fn merged<'t>(types: impl IntoIterator<Item = &'t Ty>) -> Option<Ty> {
        types
            .into_iter()
            .filter(|ty| !ty.has_failed_part())
            .try_fold(Ty::Hole, |merged, ty| merged.joined(ty))
    }

    pub fn any_failed<'t>(types: impl IntoIterator<Item = &'t Ty>) -> bool {
        types.into_iter().any(Ty::has_failed_part)
    }

    fn joined(&self, other: &Ty) -> Option<Ty> {
        match (self, other) {
            (Ty::Hole, known) | (known, Ty::Hole) => Some(known.clone()),
            (Ty::List(left), Ty::List(right)) => Some(Ty::list(left.joined(right)?)),
            (Ty::Option(left), Ty::Option(right)) => Some(Ty::option(left.joined(right)?)),
            (Ty::Result(left_ok, left_err), Ty::Result(right_ok, right_err)) => Some(Ty::result(
                left_ok.joined(right_ok)?,
                left_err.joined(right_err)?,
            )),
            (left, right) if left == right => Some(left.clone()),
            _ => None,
        }
    }

    pub fn fits(&self, expected: &Ty) -> bool {
        match (self, expected) {
            (Ty::Hole | Ty::Unknown, _) | (_, Ty::Hole | Ty::Unknown) => true,
            (Ty::List(found), Ty::List(wanted)) | (Ty::Option(found), Ty::Option(wanted)) => {
                found.fits(wanted)
            }
            (Ty::Result(found_ok, found_err), Ty::Result(wanted_ok, wanted_err)) => {
                found_ok.fits(wanted_ok) && found_err.fits(wanted_err)
            }
            (found, wanted) => found == wanted,
        }
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ty::Int => write!(f, "Int"),
            Ty::Float => write!(f, "Float"),
            Ty::Bool => write!(f, "Bool"),
            Ty::Str => write!(f, "String"),
            Ty::Unit => write!(f, "Unit"),
            Ty::List(item) => write!(f, "List[{item}]"),
            Ty::Option(value) => write!(f, "Option[{value}]"),
            Ty::Result(ok, err) => write!(f, "Result[{ok}, {err}]"),
            Ty::Record(declared) | Ty::Choice(declared) => write!(f, "{}", declared.name),
            Ty::Handle(handle) => write!(f, "{}", handle.name()),
            Ty::Hole | Ty::Unknown => write!(f, "?"),
        }
    }
}
