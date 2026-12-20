use pappaya_syntax::ast::TypeExpr;

pub(super) const INT: &str = "Int";
pub(super) const FLOAT: &str = "Float";
pub(super) const STRING: &str = "String";
pub(super) const BOOL: &str = "Bool";
pub(super) const UNIT: &str = "Unit";
pub(super) const LIST: &str = "List";
pub(super) const OPTION: &str = "Option";
pub(super) const RESULT: &str = "Result";
pub(super) const IO_ERROR: &str = "IoError";
pub(super) const STDOUT: &str = "Stdout";
pub(super) const STDERR: &str = "Stderr";

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Ty {
    pub(super) name: String,
    pub(super) args: Vec<Typed>,
}

pub(super) type Typed = Option<Ty>;

impl Ty {
    pub(super) fn plain(name: &str) -> Ty {
        Ty::of(name, Vec::new())
    }

    pub(super) fn of(name: &str, args: Vec<Typed>) -> Ty {
        Ty {
            name: name.to_string(),
            args,
        }
    }

    pub(super) fn parsed(written: &str) -> Typed {
        let written = written.trim();
        if written == "?" || written.is_empty() {
            return None;
        }
        let Some((name, rest)) = written.split_once('[') else {
            return Some(Ty::plain(written));
        };
        let inner = rest.strip_suffix(']')?;
        Some(Ty::of(
            name,
            top_level_parts(inner).map(Ty::parsed).collect(),
        ))
    }

    pub(super) fn written(expr: &TypeExpr) -> Ty {
        Ty {
            name: expr.name.text.clone(),
            args: expr.args.iter().map(|arg| Some(Ty::written(arg))).collect(),
        }
    }

    pub(super) fn list_of_text() -> Ty {
        Ty::of(LIST, vec![Some(Ty::plain(STRING))])
    }

    pub(super) fn text_or_io_error() -> Ty {
        Ty::of(
            RESULT,
            vec![Some(Ty::plain(STRING)), Some(Ty::plain(IO_ERROR))],
        )
    }

    pub(super) fn unit_or_io_error() -> Ty {
        Ty::of(
            RESULT,
            vec![Some(Ty::plain(UNIT)), Some(Ty::plain(IO_ERROR))],
        )
    }

    pub(super) fn arg(&self, index: usize) -> Typed {
        self.args.get(index).cloned().flatten()
    }

    pub(super) fn is_result(&self) -> bool {
        self.name == RESULT
    }

    pub(super) fn is_plain(&self, name: &str) -> bool {
        self.name == name && self.args.is_empty()
    }

    pub(super) fn ok_is_unit(&self) -> bool {
        self.is_result() && is_plain(&self.arg(0), UNIT)
    }

    pub(super) fn fails_with_io(&self) -> bool {
        self.is_result() && is_plain(&self.arg(1), IO_ERROR)
    }
}

pub(super) fn first_arg(ty: Option<&Ty>) -> Typed {
    ty.and_then(|ty| ty.arg(0))
}

pub(super) fn is_plain(ty: &Typed, name: &str) -> bool {
    ty.as_ref().is_some_and(|ty| ty.is_plain(name))
}

pub(super) fn is_named(ty: Option<&Ty>, name: &str) -> bool {
    ty.is_some_and(|ty| ty.name == name)
}

fn top_level_parts(inner: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0usize;
    let mut start = 0;
    let mut parts = Vec::new();
    for (at, c) in inner.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&inner[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&inner[start..]);
    parts.into_iter()
}
