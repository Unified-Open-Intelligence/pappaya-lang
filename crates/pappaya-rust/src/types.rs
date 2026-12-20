use std::collections::BTreeSet;

use pappaya_check::resolved::{Declared, Program, Ty};

use crate::names::rust_name;

pub const RUNTIME: &str = "rt_";
pub const BOX: &str = "::std::boxed::Box";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Definition {
    Record(usize),
    Choice(usize),
}

pub struct Types<'p> {
    program: &'p Program,
    boxed: BTreeSet<(Definition, usize, usize)>,
}

impl<'p> Types<'p> {
    pub fn new(program: &'p Program) -> Types<'p> {
        let mut types = Types {
            program,
            boxed: BTreeSet::new(),
        };
        types.boxed = types.recursive_parts();
        types
    }

    pub fn program(&self) -> &'p Program {
        self.program
    }

    pub fn is_copy(ty: &Ty) -> bool {
        matches!(
            ty,
            Ty::Int | Ty::Float | Ty::Bool | Ty::Unit | Ty::Handle(_) | Ty::Hole | Ty::Unknown
        )
    }

    pub fn is_boxed(&self, definition: Definition, part: usize, position: usize) -> bool {
        self.boxed.contains(&(definition, part, position))
    }

    pub fn record_name(&self, declared: &Declared) -> String {
        rust_name(&self.program.record(declared).name)
    }

    pub fn choice_name(&self, declared: &Declared) -> String {
        if self.program.is_io_error(declared) {
            format!("{RUNTIME}::IoError")
        } else {
            rust_name(&self.program.choice(declared).name)
        }
    }

    pub fn rust(&self, ty: &Ty) -> String {
        self.spelled(ty, "<")
    }

    pub fn path(&self, ty: &Ty) -> String {
        self.spelled(ty, "::<")
    }

    fn spelled(&self, ty: &Ty, generics: &str) -> String {
        match ty {
            Ty::Int => "i64".into(),
            Ty::Float => "f64".into(),
            Ty::Bool => "bool".into(),
            Ty::Str => "String".into(),
            Ty::Unit => "()".into(),
            Ty::Hole | Ty::Unknown => format!("{RUNTIME}::Never"),
            Ty::List(item) => format!("{RUNTIME}::List{generics}{}>", self.rust(item)),
            Ty::Option(value) => format!("Option{generics}{}>", self.rust(value)),
            Ty::Result(ok, err) => {
                format!("Result{generics}{}, {}>", self.rust(ok), self.rust(err))
            }
            Ty::Record(declared) => self.record_name(declared),
            Ty::Choice(declared) => self.choice_name(declared),
            Ty::Handle(handle) => format!("{RUNTIME}::{}", handle.name()),
        }
    }

    pub fn part(&self, ty: &Ty, boxed: bool) -> String {
        if boxed {
            format!("{BOX}<{}>", self.rust(ty))
        } else {
            self.rust(ty)
        }
    }

    fn definition_of(ty: &Ty) -> Option<Definition> {
        match ty {
            Ty::Record(declared) => Some(Definition::Record(declared.position())),
            Ty::Choice(declared) => Some(Definition::Choice(declared.position())),
            _ => None,
        }
    }

    fn held_inline(ty: &Ty, found: &mut Vec<Definition>) {
        match ty {
            Ty::Option(value) => Self::held_inline(value, found),
            Ty::Result(ok, err) => {
                Self::held_inline(ok, found);
                Self::held_inline(err, found);
            }
            other => found.extend(Self::definition_of(other)),
        }
    }

    fn parts(&self, definition: Definition) -> Vec<(usize, usize, &'p Ty)> {
        match definition {
            Definition::Record(position) => self.program.records()[position]
                .types
                .iter()
                .enumerate()
                .map(|(field, ty)| (0, field, ty))
                .collect(),
            Definition::Choice(position) => self.program.choices()[position]
                .payloads
                .iter()
                .enumerate()
                .flat_map(|(option, payload)| {
                    payload
                        .iter()
                        .enumerate()
                        .map(move |(value, ty)| (option, value, ty))
                })
                .collect(),
        }
    }

    fn inline_neighbours(&self, definition: Definition) -> Vec<Definition> {
        let mut found = Vec::new();
        for (_, _, ty) in self.parts(definition) {
            Self::held_inline(ty, &mut found);
        }
        found
    }

    fn reaches(&self, from: Definition, target: Definition) -> bool {
        let mut seen = BTreeSet::new();
        let mut pending = vec![from];
        while let Some(current) = pending.pop() {
            if current == target {
                return true;
            }
            if seen.insert(current) {
                pending.extend(self.inline_neighbours(current));
            }
        }
        false
    }

    pub fn size(ty: &Ty) -> usize {
        1 + match ty {
            Ty::List(inner) | Ty::Option(inner) => Self::size(inner),
            Ty::Result(ok, err) => Self::size(ok) + Self::size(err),
            _ => 0,
        }
    }

    pub fn declared_size(&self) -> usize {
        let definitions = (0..self.program.records().len())
            .map(Definition::Record)
            .chain(
                (0..self.program.choices().len())
                    .filter(|position| !self.program.is_io_error_at(*position))
                    .map(Definition::Choice),
            );
        definitions
            .map(|definition| {
                1 + self
                    .parts(definition)
                    .into_iter()
                    .map(|(_, _, ty)| Self::size(ty))
                    .sum::<usize>()
            })
            .sum()
    }

    fn recursive_parts(&self) -> BTreeSet<(Definition, usize, usize)> {
        let definitions = (0..self.program.records().len())
            .map(Definition::Record)
            .chain((0..self.program.choices().len()).map(Definition::Choice));
        let mut boxed = BTreeSet::new();
        for definition in definitions {
            for (part, position, ty) in self.parts(definition) {
                let mut held = Vec::new();
                Self::held_inline(ty, &mut held);
                if held
                    .into_iter()
                    .any(|inner| self.reaches(inner, definition))
                {
                    boxed.insert((definition, part, position));
                }
            }
        }
        boxed
    }
}
