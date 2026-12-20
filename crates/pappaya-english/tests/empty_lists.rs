use std::collections::BTreeSet;
use std::thread;

use pappaya_english::{SourceFile, check};

const LEAF: &str = "(an empty list of numbers)";
const FAILS_WITH_TEXT: &str = "The program gives back nothing or failure of text.\n";
const DEEPEST: usize = 3;

#[derive(Clone, PartialEq, Debug)]
enum Ty {
    Number,
    Text,
    Nothing,
    List(Box<Ty>),
    Optional(Box<Ty>),
    Outcome(Box<Ty>, Box<Ty>),
    Unknown,
}

fn list(item: Ty) -> Ty {
    Ty::List(Box::new(item))
}

fn optional(inner: Ty) -> Ty {
    Ty::Optional(Box::new(inner))
}

fn outcome(success: Ty, failure: Ty) -> Ty {
    Ty::Outcome(Box::new(success), Box::new(failure))
}

impl Ty {
    fn item(&self) -> Ty {
        match self {
            Ty::List(item) => (**item).clone(),
            _ => Ty::Unknown,
        }
    }

    fn success(&self) -> Ty {
        match self {
            Ty::Outcome(success, _) => (**success).clone(),
            _ => Ty::Unknown,
        }
    }

    fn failure(&self) -> Ty {
        match self {
            Ty::Outcome(_, failure) => (**failure).clone(),
            _ => Ty::Unknown,
        }
    }

    fn agrees(&self, other: &Ty) -> bool {
        match (self, other) {
            (Ty::Unknown, _) | (_, Ty::Unknown) => true,
            (Ty::List(a), Ty::List(b)) | (Ty::Optional(a), Ty::Optional(b)) => a.agrees(b),
            (Ty::Outcome(a, e), Ty::Outcome(b, f)) => a.agrees(b) && e.agrees(f),
            _ => self == other,
        }
    }

    fn merge(self, other: Ty) -> Ty {
        match (self, other) {
            (Ty::Unknown, other) => other,
            (Ty::List(a), Ty::List(b)) => list(a.merge(*b)),
            (Ty::Optional(a), Ty::Optional(b)) => optional(a.merge(*b)),
            (Ty::Outcome(a, e), Ty::Outcome(b, f)) => outcome(a.merge(*b), e.merge(*f)),
            (known, _) => known,
        }
    }

    fn fill(&self, known: &Ty) -> Ty {
        match (self, known) {
            (Ty::Unknown, known) => known.clone(),
            (Ty::List(a), Ty::List(b)) => list(a.fill(b)),
            (Ty::Optional(a), Ty::Optional(b)) => optional(a.fill(b)),
            (Ty::Outcome(a, e), Ty::Outcome(b, f)) => outcome(a.fill(b), e.fill(f)),
            (partial, _) => partial.clone(),
        }
    }

    fn has_holes(&self) -> bool {
        match self {
            Ty::Unknown => true,
            Ty::List(inner) | Ty::Optional(inner) => inner.has_holes(),
            Ty::Outcome(a, e) => a.has_holes() || e.has_holes(),
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Wrapper {
    Brackets,
    Some,
    SuccessWith,
    FailureWith,
    TheSuccessOf,
    AListOf,
    TheItemAt,
}

const WRAPPERS: [Wrapper; 7] = [
    Wrapper::Brackets,
    Wrapper::Some,
    Wrapper::SuccessWith,
    Wrapper::FailureWith,
    Wrapper::TheSuccessOf,
    Wrapper::AListOf,
    Wrapper::TheItemAt,
];

impl Wrapper {
    fn written(self, inner: &str) -> String {
        match self {
            Wrapper::Brackets => format!("({inner})"),
            Wrapper::Some => format!("some {inner}"),
            Wrapper::SuccessWith => format!("success with {inner}"),
            Wrapper::FailureWith => format!("failure with {inner}"),
            Wrapper::TheSuccessOf => format!("the success of {inner}"),
            Wrapper::AListOf => format!("a list of {inner}"),
            Wrapper::TheItemAt => format!("the item at position 0 in {inner}"),
        }
    }
}

fn unbracketed(chain: &[Wrapper]) -> &[Wrapper] {
    let start = chain
        .iter()
        .position(|w| *w != Wrapper::Brackets)
        .unwrap_or(chain.len());
    &chain[start..]
}

fn reader_kind(chain: &[Wrapper], reads_written_kinds: bool) -> Ty {
    match chain.split_first() {
        None if reads_written_kinds => list(Ty::Number),
        None => list(Ty::Unknown),
        Some((wrapper, rest)) => {
            let inner = reader_kind(rest, reads_written_kinds);
            match wrapper {
                Wrapper::Brackets => inner,
                Wrapper::Some => optional(inner),
                Wrapper::SuccessWith => outcome(inner, Ty::Unknown),
                Wrapper::FailureWith => outcome(Ty::Unknown, inner),
                Wrapper::TheSuccessOf => inner.success(),
                Wrapper::AListOf => list(inner),
                Wrapper::TheItemAt => inner.item(),
            }
        }
    }
}

fn reader_kind_expecting(chain: &[Wrapper], expected: &Ty, failure: &Ty) -> Ty {
    let Some((wrapper, rest)) = chain.split_first() else {
        return list(Ty::Number);
    };
    let inner = |wanted: &Ty| reader_kind_expecting(rest, wanted, failure);
    match wrapper {
        Wrapper::Brackets => inner(expected),
        Wrapper::Some => match expected {
            Ty::Optional(wanted) => optional(inner(wanted)),
            _ => optional(inner(&Ty::Unknown)),
        },
        Wrapper::SuccessWith => outcome(inner(&expected.success()), Ty::Unknown),
        Wrapper::FailureWith => outcome(Ty::Unknown, inner(&expected.failure())),
        Wrapper::TheSuccessOf => inner(&outcome(expected.clone(), failure.clone())).success(),
        Wrapper::AListOf => {
            let item = expected
                .item()
                .merge(reader_kind(rest, false))
                .merge(reader_kind(rest, true));
            let found = inner(&item);
            list(item.merge(found))
        }
        Wrapper::TheItemAt => inner(&list(expected.clone())).item(),
    }
}

fn shared_kind(values: &[Operand]) -> Ty {
    let mut kind = Ty::Unknown;
    for reads_written_kinds in [false, true] {
        for value in values {
            let found = match value {
                Operand::Value(chain) => reader_kind(chain, reads_written_kinds),
                Operand::Declared(ty) => ty.clone(),
            };
            kind = kind.merge(found);
        }
    }
    kind
}

fn reader_refuses(chain: &[Wrapper], wanted: Ty, failure: &Ty) -> bool {
    let Some((wrapper, rest)) = chain.split_first() else {
        return matches!(wanted, Ty::List(_)) && !wanted.agrees(&list(Ty::Number));
    };
    let inside = match (wrapper, &wanted) {
        (Wrapper::Brackets, _) => wanted.clone(),
        (Wrapper::Some, Ty::Optional(inner)) => (**inner).clone(),
        (Wrapper::Some, _) => Ty::Unknown,
        (Wrapper::SuccessWith, _) => wanted.success(),
        (Wrapper::FailureWith, _) => wanted.failure(),
        (Wrapper::TheSuccessOf, _) => outcome(wanted.clone(), failure.clone()),
        (Wrapper::AListOf, _) => wanted
            .item()
            .merge(reader_kind(rest, false))
            .merge(reader_kind(rest, true)),
        (Wrapper::TheItemAt, _) => list(wanted.clone()),
    };
    reader_refuses(rest, inside, failure)
}

fn passes_a_failure_on(chain: &[Wrapper]) -> bool {
    match unbracketed(chain).split_first() {
        Some((Wrapper::TheSuccessOf | Wrapper::SuccessWith | Wrapper::TheItemAt, rest)) => {
            holds_a_failure(rest)
        }
        _ => false,
    }
}

fn holds_a_failure(chain: &[Wrapper]) -> bool {
    matches!(unbracketed(chain).first(), Some(Wrapper::FailureWith)) || passes_a_failure_on(chain)
}

#[derive(Clone, Copy)]
enum Want<'t> {
    Free,
    Deferred,
    Type(&'t Ty),
}

#[derive(Clone)]
enum Operand {
    Value(Vec<Wrapper>),
    Declared(Ty),
}

struct Core {
    returns: Ty,
    errors: usize,
    codes: Vec<&'static str>,
}

impl Core {
    fn new(returns: Ty) -> Core {
        Core {
            returns,
            errors: 0,
            codes: Vec::new(),
        }
    }

    fn error(&mut self, code: &'static str) {
        self.errors += 1;
        self.codes.push(code);
    }

    fn check(&mut self, operand: &Operand, want: Want<'_>) -> Ty {
        let found = self.infer(operand, want);
        match want {
            Want::Type(wanted) if !found.agrees(wanted) => {
                self.error("E0100");
                wanted.clone()
            }
            _ => found,
        }
    }

    fn infer(&mut self, operand: &Operand, want: Want<'_>) -> Ty {
        match operand {
            Operand::Declared(ty) => ty.clone(),
            Operand::Value(chain) => self.value(chain, want),
        }
    }

    fn value(&mut self, chain: &[Wrapper], want: Want<'_>) -> Ty {
        if matches!(want, Want::Free) {
            let errors = self.errors;
            let found = self.value(chain, Want::Deferred);
            if found.has_holes() && self.errors == errors {
                return self.cannot_infer_at(chain);
            }
            return found;
        }
        let wanted = match want {
            Want::Type(ty) => Some(ty),
            _ => None,
        };
        let Some((wrapper, rest)) = chain.split_first() else {
            return match wanted {
                Some(Ty::List(item)) => list((**item).clone()),
                _ => list(Ty::Unknown),
            };
        };
        let rest = Operand::Value(rest.to_vec());
        match wrapper {
            Wrapper::Brackets => self.infer(&rest, want),
            Wrapper::Some => {
                let inner = match wanted {
                    Some(Ty::Optional(inner)) => Want::Type(inner),
                    _ => Want::Deferred,
                };
                optional(self.check(&rest, inner))
            }
            Wrapper::SuccessWith | Wrapper::FailureWith => {
                let (this_side, other_side) = match (wrapper, wanted) {
                    (Wrapper::SuccessWith, Some(Ty::Outcome(ok, err))) => {
                        (Some(&**ok), Some(&**err))
                    }
                    (_, Some(Ty::Outcome(ok, err))) => (Some(&**err), Some(&**ok)),
                    _ => (None, None),
                };
                let carried = self.check(&rest, this_side.map_or(Want::Deferred, Want::Type));
                let other = other_side.cloned().unwrap_or(Ty::Unknown);
                if *wrapper == Wrapper::SuccessWith {
                    outcome(carried, other)
                } else {
                    outcome(other, carried)
                }
            }
            Wrapper::TheSuccessOf => {
                let (codes, errors) = (self.codes.len(), self.errors);
                let drafted = self.infer(&rest, Want::Deferred);
                let fits = match (&drafted, &self.returns) {
                    (_, returns) if !matches!(returns, Ty::Outcome(..) | Ty::Unknown) => false,
                    (Ty::Outcome(_, err), Ty::Outcome(_, returned)) => err.agrees(returned),
                    (Ty::Outcome(..) | Ty::Unknown, _) => true,
                    _ => false,
                };
                if !fits {
                    self.error("E0204");
                    return Ty::Unknown;
                }
                if self.errors != errors {
                    return Ty::Unknown;
                }
                self.codes.truncate(codes);
                let context = outcome(
                    wanted.cloned().unwrap_or(Ty::Unknown),
                    self.returns.failure(),
                );
                match self.infer(&rest, Want::Type(&context)) {
                    Ty::Outcome(ok, _) => *ok,
                    _ => Ty::Unknown,
                }
            }
            Wrapper::AListOf => {
                let item = match wanted {
                    Some(Ty::List(item)) => (**item).clone(),
                    _ => Ty::Unknown,
                };
                let found = self.check(&rest, Want::Type(&item));
                list(item.fill(&found))
            }
            Wrapper::TheItemAt => {
                let base = wanted.map(|ty| list(ty.clone()));
                match self.infer(&rest, base.as_ref().map_or(Want::Deferred, Want::Type)) {
                    Ty::List(item) => *item,
                    Ty::Unknown => Ty::Unknown,
                    _ => {
                        self.error("E0116");
                        Ty::Unknown
                    }
                }
            }
        }
    }

    fn keeps_a_note(chain: &[Wrapper]) -> bool {
        let mut layers = Some(Vec::new());
        for wrapper in chain.iter().rev() {
            layers = layers.and_then(|mut layers: Vec<Wrapper>| match wrapper {
                Wrapper::Brackets => Some(layers),
                Wrapper::TheItemAt => (layers.pop() == Some(Wrapper::AListOf)).then_some(layers),
                Wrapper::TheSuccessOf => {
                    (layers.pop() == Some(Wrapper::SuccessWith)).then_some(layers)
                }
                holder => {
                    layers.push(*holder);
                    Some(layers)
                }
            });
        }
        layers.is_some()
    }

    fn cannot_infer_at(&mut self, chain: &[Wrapper]) -> Ty {
        if Core::keeps_a_note(chain) {
            self.cannot_infer_a_list()
        } else {
            self.cannot_infer()
        }
    }

    fn cannot_infer(&mut self) -> Ty {
        self.error("E0112");
        Ty::Unknown
    }

    fn cannot_infer_a_list(&mut self) -> Ty {
        self.error(UNTYPED_LIST);
        Ty::Unknown
    }

    fn let_with_its_kind(&mut self, items: &[Operand], kind: &Ty) {
        match items {
            [one] => {
                self.check(one, Want::Type(kind));
            }
            _ => {
                for item in items {
                    self.check(item, Want::Type(&kind.item()));
                }
            }
        }
    }

    fn merged(&mut self, items: &[Operand]) -> Option<Ty> {
        let mut known = Ty::Unknown;
        let mut conflict = false;
        for item in items {
            let found = self.infer(item, Want::Deferred);
            conflict |= !known.agrees(&found);
            known = known.fill(&found).merge(found);
        }
        (!conflict).then_some(known)
    }

    fn noted(operand: &Operand) -> bool {
        match operand {
            Operand::Declared(_) => false,
            Operand::Value(chain) => Core::keeps_a_note(chain),
        }
    }

    fn compare(&mut self, left: &Operand, right: &Operand) {
        let errors = self.errors;
        match self.merged(&[left.clone(), right.clone()]) {
            None => self.error("E0100"),
            Some(merged) if merged.has_holes() && self.errors == errors => {
                if Core::noted(left) {
                    self.cannot_infer_a_list();
                } else {
                    self.cannot_infer();
                }
            }
            Some(_) => {}
        }
    }

    fn let_without_its_kind(&mut self, items: &[Operand]) {
        let errors = self.errors;
        match items {
            [one] => {
                self.check(one, Want::Free);
            }
            _ => match self.merged(items) {
                None => self.error("E0100"),
                Some(merged) if merged.has_holes() && self.errors == errors => {
                    if items.iter().any(Core::noted) {
                        self.cannot_infer_a_list();
                    } else {
                        self.cannot_infer();
                    }
                }
                Some(_) => {}
            },
        }
    }
}

const UNTYPED_LIST: &str = "E0112 for a list";

struct Kind {
    written: &'static str,
    ty: Ty,
    value: &'static str,
    plural: &'static str,
}

fn kinds() -> Vec<Kind> {
    vec![
        Kind {
            written: "number",
            ty: Ty::Number,
            value: "1",
            plural: "numbers",
        },
        Kind {
            written: "list of numbers",
            ty: list(Ty::Number),
            value: "an empty list of numbers",
            plural: "lists of numbers",
        },
        Kind {
            written: "list of texts",
            ty: list(Ty::Text),
            value: "an empty list of texts",
            plural: "lists of texts",
        },
        Kind {
            written: "list of lists of texts",
            ty: list(list(Ty::Text)),
            value: "an empty list of lists of texts",
            plural: "lists of lists of texts",
        },
        Kind {
            written: "optional list of texts",
            ty: optional(list(Ty::Text)),
            value: "no value",
            plural: "optional lists of texts",
        },
        Kind {
            written: "list of texts or failure of text",
            ty: outcome(list(Ty::Text), Ty::Text),
            value: "success with (an empty list of texts)",
            plural: "(list of texts or failure of text)",
        },
    ]
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    LetWithItsKind,
    LetWithNoKind,
    Set,
    GiveBack,
    Argument,
    MainArgument,
    Field,
    OptionValue,
    PushedItem,
    LeftOfIs,
    RightOfIs,
    LeftOfIsBesideACall,
    RightOfIsBesideACall,
    FirstListItem,
    LastListItem,
}

const PLACES: [Place; 15] = [
    Place::LetWithItsKind,
    Place::LetWithNoKind,
    Place::Set,
    Place::GiveBack,
    Place::Argument,
    Place::MainArgument,
    Place::Field,
    Place::OptionValue,
    Place::PushedItem,
    Place::LeftOfIs,
    Place::RightOfIs,
    Place::LeftOfIsBesideACall,
    Place::RightOfIsBesideACall,
    Place::FirstListItem,
    Place::LastListItem,
];

const KEEP: &str =
    "To keep using w ({k}) and xs (list of numbers), giving {k}:\n1. Give back the w.\n";
const CALL: &str = "(the outcome of keep using the w and (an empty list of numbers))";

impl Place {
    fn takes_a_kind(self) -> bool {
        !matches!(self, Place::LetWithNoKind | Place::MainArgument)
    }

    fn in_main(self) -> bool {
        matches!(
            self,
            Place::LetWithItsKind
                | Place::LetWithNoKind
                | Place::Set
                | Place::Argument
                | Place::Field
                | Place::OptionValue
                | Place::PushedItem
        )
    }

    fn program(self, kind: &Kind, value: &str) -> String {
        let k = kind.written;
        let checking =
            |line: String| format!("To check using w ({k}):\n1. {line}\nSay \"done\".\n");
        match self {
            Place::LetWithItsKind => format!("Let the v ({k}) be {value}.\n"),
            Place::LetWithNoKind => format!("Let the v be {value}.\n"),
            Place::Set => format!(
                "Start the v ({k}) at {}.\nSet the v to {value}.\n",
                kind.value
            ),
            Place::GiveBack => {
                let given = if value.starts_with("(failure with ") {
                    format!("success with {value}")
                } else {
                    value.to_string()
                };
                format!(
                    "To make, giving {k}:\n1. Give back {given}.\nLet the v be the outcome of make.\n"
                )
            }
            Place::Argument => {
                format!("To take using xs ({k}):\n1. Do nothing.\nTake using {value}.\n")
            }
            Place::MainArgument => {
                format!("To relay:\n1. 'main' using {value}.\nSay \"hi\".\n")
            }
            Place::Field => {
                format!(
                    "Each box has: things ({k}).\nLet the b be a new box with things {value}.\n"
                )
            }
            Place::OptionValue => format!(
                "Each reply is one of: spoken ({k}) or silent.\nLet the r be spoken with {value}.\n"
            ),
            Place::PushedItem => format!(
                "Start the xs (list of {p}) at an empty list of {p}.\nPush using the xs and {value}.\n",
                p = kind.plural
            ),
            Place::LeftOfIs => checking(format!("If {value} is the w, say \"same\".")),
            Place::RightOfIs => checking(format!("If the w is {value}, say \"same\".")),
            Place::LeftOfIsBesideACall => {
                KEEP.replace("{k}", k) + &checking(format!("If {value} is {CALL}, say \"same\"."))
            }
            Place::RightOfIsBesideACall => {
                KEEP.replace("{k}", k) + &checking(format!("If {CALL} is {value}, say \"same\"."))
            }
            Place::FirstListItem => checking(format!("Let the v be a list of {value} and the w.")),
            Place::LastListItem => checking(format!("Let the v be a list of the w and {value}.")),
        }
    }

    fn operands(self, kind: &Ty, chain: &[Wrapper]) -> Vec<Operand> {
        let value = Operand::Value(chain.to_vec());
        let other = Operand::Declared(kind.clone());
        match self {
            Place::LeftOfIs | Place::LeftOfIsBesideACall | Place::FirstListItem => {
                vec![value, other]
            }
            Place::RightOfIs | Place::RightOfIsBesideACall | Place::LastListItem => {
                vec![other, value]
            }
            _ => vec![value],
        }
    }

    fn outcome(self, kind: &Ty, chain: &[Wrapper], main_fails: bool) -> BTreeSet<&'static str> {
        let main_returns = if main_fails {
            outcome(Ty::Nothing, Ty::Text)
        } else {
            Ty::Nothing
        };
        let returns = match self {
            Place::GiveBack => kind.clone(),
            _ if self.in_main() => main_returns,
            _ => Ty::Nothing,
        };
        let failure = returns.failure();
        let boxed = self == Place::GiveBack && chain.first() == Some(&Wrapper::FailureWith);
        let mut operands = self.operands(kind, chain);
        let (reader_wants, core_wants) = match self {
            Place::LetWithNoKind => (Ty::Unknown, None),
            Place::MainArgument => (list(Ty::Text), Some(list(Ty::Text))),
            Place::GiveBack if boxed => {
                let mut whole = vec![Wrapper::SuccessWith];
                whole.extend_from_slice(chain);
                operands = vec![Operand::Value(whole)];
                (Ty::Unknown, Some(kind.clone()))
            }
            Place::GiveBack => self.given_back(kind, chain),
            Place::LeftOfIs
            | Place::RightOfIs
            | Place::LeftOfIsBesideACall
            | Place::RightOfIsBesideACall
            | Place::FirstListItem
            | Place::LastListItem => (shared_kind(&operands), None),
            _ => (kind.clone(), Some(kind.clone())),
        };
        if reader_refuses(chain, reader_wants.clone(), &failure) {
            return BTreeSet::from(["G0009"]);
        }
        let mut core = Core::new(returns);
        let kept_kind = self
            .kind_a_let_keeps(&operands, &failure)
            .filter(|kept| !kept.has_holes());
        match self {
            Place::LeftOfIs
            | Place::RightOfIs
            | Place::LeftOfIsBesideACall
            | Place::RightOfIsBesideACall => core.compare(&operands[0], &operands[1]),
            _ if kept_kind.is_some() => {
                let kind = kept_kind.unwrap_or(Ty::Unknown);
                core.let_with_its_kind(&operands, &kind);
            }
            Place::FirstListItem | Place::LastListItem => core.let_without_its_kind(&operands),
            Place::LetWithNoKind if unbracketed(chain).is_empty() => {
                core.check(&operands[0], Want::Type(&list(Ty::Number)));
            }
            Place::LetWithNoKind => core.let_without_its_kind(&operands),
            _ => {
                let wanted = core_wants.unwrap_or(Ty::Unknown);
                core.check(&operands[0], Want::Type(&wanted));
            }
        }
        core.codes
            .into_iter()
            .take(1)
            .map(|code| match code {
                UNTYPED_LIST => "G0003",
                code => code,
            })
            .collect()
    }

    fn kind_a_let_keeps(self, operands: &[Operand], failure: &Ty) -> Option<Ty> {
        let mapped = |operand: &Operand, wanted: &Ty| match operand {
            Operand::Value(chain) => reader_kind_expecting(chain, wanted, failure),
            Operand::Declared(ty) => ty.clone(),
        };
        match self {
            Place::LetWithNoKind => Some(mapped(&operands[0], &Ty::Unknown)),
            Place::FirstListItem | Place::LastListItem => {
                let mut item = shared_kind(operands);
                for operand in operands {
                    let found = mapped(operand, &item);
                    item = item.merge(found);
                }
                Some(list(item))
            }
            _ => None,
        }
    }

    fn given_back(self, kind: &Ty, chain: &[Wrapper]) -> (Ty, Option<Ty>) {
        let Ty::Outcome(ok, _) = kind else {
            return (kind.clone(), Some(kind.clone()));
        };
        let top = unbracketed(chain).first().copied();
        let whole = passes_a_failure_on(chain)
            || matches!(top, Some(Wrapper::SuccessWith | Wrapper::FailureWith));
        if whole {
            return (kind.clone(), Some(kind.clone()));
        }
        let mapped = reader_kind_expecting(chain, ok, &kind.failure());
        let wrapped = !matches!(mapped, Ty::Outcome(..));
        let core = if wrapped {
            (**ok).clone()
        } else {
            kind.clone()
        };
        ((**ok).clone(), Some(core))
    }
}

fn codes_of(text: &str) -> BTreeSet<&'static str> {
    let files = vec![SourceFile {
        name: "main.pap".to_string(),
        text: text.to_string(),
    }];
    match check(&files) {
        Ok(_) => BTreeSet::new(),
        Err(refusal) => [refusal].iter().map(|r| r.kind.id()).collect(),
    }
}

fn wrapper_chains() -> Vec<Vec<Wrapper>> {
    let mut chains = vec![Vec::new()];
    let mut last = vec![Vec::new()];
    for _ in 0..DEEPEST {
        last = last
            .iter()
            .flat_map(|chain: &Vec<Wrapper>| {
                WRAPPERS.iter().map(move |wrapper| {
                    let mut longer = chain.clone();
                    longer.push(*wrapper);
                    longer
                })
            })
            .collect();
        chains.extend(last.iter().cloned());
    }
    chains
}

fn written(chain: &[Wrapper]) -> String {
    let inner = chain.iter().rev().fold(LEAF.to_string(), |inner, wrapper| {
        let term = if inner.starts_with('(') {
            inner
        } else {
            format!("({inner})")
        };
        wrapper.written(&term)
    });
    if inner.starts_with('(') {
        inner
    } else {
        format!("({inner})")
    }
}

#[derive(Default, Clone, Copy)]
struct Classes {
    g0009: usize,
    g0003: usize,
    core: usize,
    accepted: usize,
}

impl Classes {
    fn count(&mut self, codes: &BTreeSet<&'static str>) {
        if codes.contains("G0009") {
            self.g0009 += 1;
        } else if codes.contains("G0003") {
            self.g0003 += 1;
        } else if codes.is_empty() {
            self.accepted += 1;
        } else {
            self.core += 1;
        }
    }

    fn add(&mut self, other: Classes) {
        self.g0009 += other.g0009;
        self.g0003 += other.g0003;
        self.core += other.core;
        self.accepted += other.accepted;
    }
}

#[derive(Default)]
struct Tally {
    tried: usize,
    expected: Classes,
    observed: Classes,
    failures: Vec<String>,
}

fn try_chain(chain: &[Wrapper], tally: &mut Tally) {
    let value = written(chain);
    for (header, main_fails) in [("", false), (FAILS_WITH_TEXT, true)] {
        for place in PLACES {
            if main_fails && !place.in_main() {
                continue;
            }
            let all = kinds();
            let tried_kinds = if place.takes_a_kind() {
                &all[..]
            } else {
                &all[..1]
            };
            for kind in tried_kinds {
                let text = format!("{header}{}", place.program(kind, &value));
                let wanted = place.outcome(&kind.ty, chain, main_fails);
                tally.tried += 1;
                tally.expected.count(&wanted);
                let got = codes_of(&text);
                tally.observed.count(&got);
                if got != wanted {
                    tally.failures.push(format!(
                        "{place:?} {chain:?} differs from the oracle: {got:?}, not {wanted:?}:\n{text}"
                    ));
                }
            }
        }
    }
}

#[test]
fn every_place_and_both_orders_give_the_first_code_the_reader_and_the_core_rules_give() {
    let chains = wrapper_chains();
    let parts: Vec<Tally> = thread::scope(|scope| {
        let workers: Vec<_> = chains
            .chunks(chains.len().div_ceil(8))
            .map(|part| {
                scope.spawn(move || {
                    let mut tally = Tally::default();
                    for chain in part {
                        try_chain(chain, &mut tally);
                    }
                    tally
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).collect()
    });
    let mut tally = Tally::default();
    for part in parts {
        tally.tried += part.tried;
        tally.expected.add(part.expected);
        tally.observed.add(part.observed);
        tally.failures.extend(part.failures);
    }
    assert!(
        tally.failures.is_empty(),
        "{}\n{} of {} programs",
        tally
            .failures
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n"),
        tally.failures.len(),
        tally.tried
    );
    assert_eq!(tally.tried, PROGRAMS, "the programs generated");
    let expected = Classes {
        g0009: REFUSED_AS_G0009,
        g0003: REFUSED_AS_G0003,
        core: REFUSED_BY_THE_CORE,
        accepted: ACCEPTED,
    };
    for (side, classes) in [("expected", tally.expected), ("observed", tally.observed)] {
        assert_eq!(
            classes.g0009, expected.g0009,
            "the programs {side} refused as G0009"
        );
        assert_eq!(
            classes.g0003, expected.g0003,
            "the programs {side} refused as G0003, an empty list whose kind nothing keeps"
        );
        assert_eq!(
            classes.core, expected.core,
            "the programs {side} refused by the core"
        );
        assert_eq!(
            classes.accepted, expected.accepted,
            "the programs {side} accepted"
        );
    }
}

const PROGRAMS: usize = 46800;
const REFUSED_AS_G0009: usize = 4828;
const REFUSED_AS_G0003: usize = 244;
const REFUSED_BY_THE_CORE: usize = 41165;
const ACCEPTED: usize = 563;

#[test]
fn an_empty_list_of_numbers_where_a_list_of_texts_is_wanted_is_g0009() {
    assert_eq!(
        codes_of("Let the v (list of texts) be (an empty list of numbers).\n"),
        BTreeSet::from(["G0009"])
    );
}

#[test]
fn a_failure_holding_an_empty_list_in_a_let_with_no_kind_is_g0003() {
    assert_eq!(
        codes_of("Let the v be (failure with (an empty list of numbers)).\n"),
        BTreeSet::from(["G0003"])
    );
}

#[test]
fn some_empty_list_where_a_number_is_wanted_is_the_cores_e0100() {
    assert_eq!(
        codes_of("Let the v (number) be (some (an empty list of numbers)).\n"),
        BTreeSet::from(["E0100"])
    );
}

#[test]
fn a_failure_holding_an_item_of_an_empty_list_in_a_let_with_no_kind_is_the_cores_e0112() {
    assert_eq!(
        codes_of(
            "Let the v be (failure with (the item at position 0 in (an empty list of numbers))).\n"
        ),
        BTreeSet::from(["E0112"])
    );
}

#[test]
fn a_failure_holding_the_empty_list_taken_out_of_a_list_in_a_let_with_no_kind_is_g0003() {
    assert_eq!(
        codes_of(
            "Let the v be (failure with (the item at position 0 in (a list of (an empty list of numbers)))).\n"
        ),
        BTreeSet::from(["G0003"])
    );
}

#[test]
fn a_failure_holding_the_empty_list_taken_out_of_a_success_in_a_let_with_no_kind_is_g0003() {
    assert_eq!(
        codes_of(&format!(
            "{FAILS_WITH_TEXT}Let the v be (failure with (the success of (success with (an empty list of numbers)))).\n"
        )),
        BTreeSet::from(["G0003"])
    );
}

const BESIDE_A_LIST_OF_ONE: [(&str, &str); 4] = [
    (
        "(failure with (the item at position 0 in (a list of (an empty list of numbers) and (a list of 1))))",
        "G0003",
    ),
    (
        "(failure with (the item at position 1 in (a list of (an empty list of numbers) and (a list of 1))))",
        "E0112",
    ),
    (
        "(failure with (the item at position 0 in (a list of (a list of 1) and (an empty list of numbers))))",
        "E0112",
    ),
    (
        "(failure with (the item at position 1 in (a list of (a list of 1) and (an empty list of numbers))))",
        "G0003",
    ),
];

#[test]
fn the_item_taken_out_is_g0003_only_when_it_is_the_written_empty_list_in_either_order() {
    for (value, code) in BESIDE_A_LIST_OF_ONE {
        assert_eq!(
            codes_of(&format!("Let the v be {value}.\n")),
            BTreeSet::from([code]),
            "{value}"
        );
    }
}

#[test]
fn an_item_past_the_last_is_the_cores_e0112() {
    assert_eq!(
        codes_of(
            "Let the v be (failure with (the item at position 2 in (a list of (an empty list of numbers) and (a list of 1)))).\n"
        ),
        BTreeSet::from(["E0112"])
    );
}

const TAKEN_FROM_A_LATER_ITEM: [(&str, &str); 4] = [
    (
        "(failure with (the item at position 0 in (the item at position 1 in (a list of (a list of (a list of 1)) and (a list of (an empty list of numbers))))))",
        "G0003",
    ),
    (
        "(failure with (the item at position 0 in (the item at position 0 in (a list of (a list of (a list of 1)) and (a list of (an empty list of numbers))))))",
        "E0112",
    ),
    (
        "(failure with (the success of (the item at position 1 in (a list of (failure with \"no\") and (success with (an empty list of numbers))))))",
        "G0003",
    ),
    (
        "(failure with (the success of (the item at position 0 in (a list of (success with (a list of 1)) and (success with (an empty list of numbers))))))",
        "E0112",
    ),
];

#[test]
fn an_item_or_a_success_taken_out_of_a_later_item_follows_that_item() {
    for (value, code) in TAKEN_FROM_A_LATER_ITEM {
        assert_eq!(
            codes_of(&format!("{FAILS_WITH_TEXT}Let the v be {value}.\n")),
            BTreeSet::from([code]),
            "{value}"
        );
    }
}

const AT_A_POSITION_KNOWN_ONLY_WHEN_RUN: [(&str, &str); 3] = [
    (
        "(failure with (the item at position the n in (a list of (an empty list of numbers) and (an empty list of numbers))))",
        "G0003",
    ),
    (
        "(failure with (the item at position the n in (a list of (success with (an empty list of numbers)) and (success with (an empty list of numbers)))))",
        "G0003",
    ),
    (
        "(failure with (the item at position the n in (a list of (an empty list of numbers) and (a list of 1))))",
        "E0112",
    ),
];

#[test]
fn an_item_at_a_position_known_only_when_run_is_g0003_only_when_every_item_holds_the_list() {
    for (value, code) in AT_A_POSITION_KNOWN_ONLY_WHEN_RUN {
        assert_eq!(
            codes_of(&format!("Let the n be 0.\nLet the v be {value}.\n")),
            BTreeSet::from([code]),
            "{value}"
        );
    }
}

const NOT_HELD_BY_EVERY_ITEM_KNOWN_ONLY_WHEN_RUN: [&str; 2] = [
    "(failure with (the item at position 1 in (the item at position the n in (a list of (a list of (a list of 1) and (an empty list of numbers)) and (a list of (an empty list of numbers))))))",
    "(failure with (the item at position the n in (a list of (success with (an empty list of numbers)) and (failure with (an empty list of texts)))))",
];

#[test]
fn an_item_known_only_when_run_is_the_cores_e0112_when_one_list_lacks_its_place_or_the_lists_differ()
 {
    for value in NOT_HELD_BY_EVERY_ITEM_KNOWN_ONLY_WHEN_RUN {
        assert_eq!(
            codes_of(&format!("Let the n be 0.\nLet the v be {value}.\n")),
            BTreeSet::from(["E0112"]),
            "{value}"
        );
    }
}

#[test]
fn an_item_of_an_empty_list_of_numbers_where_a_number_is_wanted_is_accepted() {
    assert_eq!(
        codes_of("Let the v (number) be (the item at position 0 in (an empty list of numbers)).\n"),
        BTreeSet::new()
    );
}

const GET_SHAPES: [(&str, &str); 4] = [
    ("(a list of (an empty list of {W}))", "list of {D}"),
    (
        "(a list of (an empty list of {W}) and (an empty list of {W}))",
        "list of {D}",
    ),
    (
        "(a list of (a list of (an empty list of {W})))",
        "list of lists of {D}",
    ),
    (
        "(a list of (an empty list of {W}) and (a list of {V}))",
        "list of {D}",
    ),
];

fn item_of(plural: &str) -> &'static str {
    match plural {
        "numbers" => "1",
        "texts" => "\"a\"",
        _ => "1.5",
    }
}

const PLURALS: [&str; 3] = ["numbers", "texts", "decimals"];

#[test]
fn get_wants_the_kind_its_declared_result_holds_of_every_empty_list_inside_its_list() {
    let mut failures = Vec::new();
    let mut refused = 0;
    let mut tried = 0;
    for (shape, result) in GET_SHAPES {
        for written in PLURALS {
            for declared in PLURALS {
                tried += 1;
                let text = format!(
                    "Let the n (optional {}) be the result of get using {} and 0.\n",
                    result.replace("{D}", declared),
                    shape
                        .replace("{W}", written)
                        .replace("{V}", item_of(written))
                );
                let files = vec![SourceFile {
                    name: "main.pap".to_string(),
                    text: text.clone(),
                }];
                let got: Vec<(String, String)> = match check(&files) {
                    Ok(_) => Vec::new(),
                    Err(refusal) => [refusal]
                        .into_iter()
                        .map(|r| (r.kind.id().to_string(), r.message))
                        .collect(),
                };
                let wanted: Vec<(String, String)> = if written == declared {
                    Vec::new()
                } else {
                    refused += 1;
                    vec![(
                        "G0009".to_string(),
                        format!(
                            "an empty list of {written} is given where a list of {declared} is wanted"
                        ),
                    )]
                };
                if got != wanted {
                    failures.push(format!("{got:?}, not {wanted:?}:\n{text}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(
        (tried, refused),
        (36, 24),
        "the programs and the refused ones"
    );
}
