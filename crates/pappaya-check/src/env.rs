use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use pappaya_diag::{Code, Diagnostic, Span, diag};
use pappaya_syntax::ast::{
    ConstDef, EnumDef, ExprKind, FnDef, Ident, Item, Lit, Mode, NONE, Param, Program, StructDef,
    TypeExpr, Wrapper,
};

use crate::builtins::reserved_builtin;
use crate::rejected::{Lowered, Rejected, reject};
use crate::resolved::{
    ChoiceLayout, ChoiceShape, Entry, FunctionId, Handle, IO_ERROR, Input, IoFailure, Layout,
    Layouts, LocalId, RecordLayout, RecordShape, Variable,
};
use crate::types::{Choice, Declared, Record, Ty};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuiltinType {
    Int,
    Float,
    Bool,
    String,
    Unit,
    List,
    Option,
    Result,
}

impl BuiltinType {
    const ALL: [BuiltinType; 8] = [
        BuiltinType::Int,
        BuiltinType::Float,
        BuiltinType::Bool,
        BuiltinType::String,
        BuiltinType::Unit,
        BuiltinType::List,
        BuiltinType::Option,
        BuiltinType::Result,
    ];

    fn name(self) -> &'static str {
        match self {
            BuiltinType::Int => "Int",
            BuiltinType::Float => "Float",
            BuiltinType::Bool => "Bool",
            BuiltinType::String => "String",
            BuiltinType::Unit => "Unit",
            BuiltinType::List => "List",
            BuiltinType::Option => "Option",
            BuiltinType::Result => "Result",
        }
    }

    fn named(name: &str) -> Option<BuiltinType> {
        Self::ALL.into_iter().find(|ty| ty.name() == name)
    }
}

pub fn builtin_type_names() -> impl Iterator<Item = &'static str> {
    BuiltinType::ALL.into_iter().map(BuiltinType::name)
}

fn is_built_in(name: &str) -> bool {
    reserved_builtin(name).is_some()
        || BuiltinType::named(name).is_some()
        || Wrapper::named(name).is_some()
        || Handle::named(name).is_some()
        || name == NONE
        || name == IO_ERROR
}

#[derive(Debug, Clone)]
pub struct FnSig {
    pub id: FunctionId,
    pub span: Span,
    pub params: Vec<(Mode, Ty)>,
    pub ret: Ty,
}

#[derive(Debug, Clone)]
pub struct Constant {
    pub ty: Ty,
    pub(crate) value: Lowered<Lit>,
}

#[derive(Debug)]
pub struct Globals<'p> {
    records: Vec<Record>,
    choices: Vec<Choice>,
    record_shapes: Vec<Arc<RecordShape>>,
    choice_shapes: Vec<Arc<ChoiceShape>>,
    types: HashMap<String, Ty>,
    io_error: Declared,
    pub functions: HashMap<String, FnSig>,
    pub constants: HashMap<String, Constant>,
    pub(crate) definitions: Vec<(&'p FnDef, FnSig)>,
}

enum Claim<'p> {
    Record(&'p StructDef, Option<Declared>),
    Choice(&'p EnumDef, Option<Declared>),
    Function(&'p FnDef, bool),
    Constant(&'p ConstDef, bool),
}

pub(crate) fn item_name(item: &Item) -> &Ident {
    match item {
        Item::Struct(s) => &s.name,
        Item::Enum(e) => &e.name,
        Item::Function(f) => &f.name,
        Item::Const(c) => &c.name,
    }
}

fn report_repeats<'a>(
    names: impl IntoIterator<Item = &'a Ident>,
    what: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut seen = HashSet::new();
    for name in names {
        if !seen.insert(name.text.as_str()) {
            diagnostics.push(diag(
                Code::DuplicateDefinition,
                name.span,
                format!("{what} `{}` is defined twice", name.text),
            ));
        }
    }
}

fn claims_name(
    item: &Item,
    claimed: &mut HashSet<String>,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    let name = item_name(item);
    if is_built_in(&name.text) {
        diagnostics.push(diag(
            Code::DuplicateDefinition,
            name.span,
            format!("`{}` is a built-in name and cannot be redefined", name.text),
        ));
        false
    } else if !claimed.insert(name.text.clone()) {
        diagnostics.push(diag(
            Code::DuplicateDefinition,
            name.span,
            format!("`{}` is already defined", name.text),
        ));
        false
    } else {
        true
    }
}

impl<'p> Globals<'p> {
    fn with_io_error() -> Globals<'p> {
        let io_error = Declared::new(0, IO_ERROR);
        Globals {
            records: Vec::new(),
            choices: vec![Choice {
                name: IO_ERROR.to_string(),
                span: None,
                options: IoFailure::ALL
                    .iter()
                    .map(|failure| failure.name().to_string())
                    .collect(),
                payloads: vec![vec![Ty::Str]; IoFailure::ALL.len()],
            }],
            record_shapes: Vec::new(),
            choice_shapes: Vec::new(),
            types: HashMap::from([(IO_ERROR.to_string(), Ty::Choice(io_error.clone()))]),
            io_error,
            functions: HashMap::new(),
            constants: HashMap::new(),
            definitions: Vec::new(),
        }
    }

    pub fn collect(program: &'p Program, diagnostics: &mut Vec<Diagnostic>) -> Globals<'p> {
        let mut globals = Globals::with_io_error();
        let claims = globals.declare_items(program, diagnostics);
        for claim in claims {
            globals.register(claim, diagnostics);
        }
        globals.seal_shapes();
        globals
    }

    fn seal_shapes(&mut self) {
        let layouts = Layouts {
            records: self
                .records
                .iter()
                .map(|record| {
                    let fields = record
                        .fields()
                        .map(|(name, ty)| (name.to_string(), layout(ty)))
                        .collect();
                    RecordLayout {
                        name: record.name.clone(),
                        fields,
                    }
                })
                .collect(),
            choices: self
                .choices
                .iter()
                .map(|choice| {
                    let options = choice
                        .options
                        .iter()
                        .zip(&choice.payloads)
                        .map(|(name, payload)| (name.clone(), payload.iter().map(layout).collect()))
                        .collect();
                    ChoiceLayout {
                        name: choice.name.clone(),
                        options,
                    }
                })
                .collect(),
        };
        let (records, choices) = layouts
            .seal()
            .expect("the checker's layouts name only the types it declared");
        self.record_shapes = records.into_iter().map(Arc::new).collect();
        self.choice_shapes = choices.into_iter().map(Arc::new).collect();
    }

    pub fn io_error(&self) -> Ty {
        Ty::Choice(self.io_error.clone())
    }

    pub(crate) fn definitions_of_types(&self) -> (Vec<Record>, Vec<Choice>) {
        (self.records.clone(), self.choices.clone())
    }

    pub(crate) fn io_error_shape(&self) -> Arc<ChoiceShape> {
        self.choice_shape(&self.io_error).clone()
    }

    pub fn record(&self, declared: &Declared) -> &Record {
        &self.records[declared.position()]
    }

    pub fn record_shape(&self, declared: &Declared) -> &Arc<RecordShape> {
        &self.record_shapes[declared.position()]
    }

    pub fn choice_shape(&self, declared: &Declared) -> &Arc<ChoiceShape> {
        &self.choice_shapes[declared.position()]
    }

    pub fn choice(&self, declared: &Declared) -> &Choice {
        &self.choices[declared.position()]
    }

    pub fn record_named(&self, name: &str) -> Option<(&Declared, &Record)> {
        match self.types.get(name) {
            Some(Ty::Record(declared)) => Some((declared, self.record(declared))),
            _ => None,
        }
    }

    pub fn choice_named(&self, name: &str) -> Option<(&Declared, &Choice)> {
        match self.types.get(name) {
            Some(Ty::Choice(declared)) => Some((declared, self.choice(declared))),
            _ => None,
        }
    }

    fn declare_items(
        &mut self,
        program: &'p Program,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Vec<Claim<'p>> {
        let mut claimed = HashSet::new();
        program
            .items
            .iter()
            .map(|item| {
                let owns_name = claims_name(item, &mut claimed, diagnostics);
                match item {
                    Item::Struct(s) => Claim::Record(s, owns_name.then(|| self.declare_record(s))),
                    Item::Enum(e) => Claim::Choice(e, owns_name.then(|| self.declare_choice(e))),
                    Item::Function(f) => Claim::Function(f, owns_name),
                    Item::Const(c) => Claim::Constant(c, owns_name),
                }
            })
            .collect()
    }

    fn declare_record(&mut self, record: &StructDef) -> Declared {
        let declared = Declared::new(self.records.len(), &record.name.text);
        self.records.push(Record {
            name: record.name.text.clone(),
            span: Some(record.span),
            fields: record
                .fields
                .iter()
                .map(|(name, _)| name.text.clone())
                .collect(),
            types: Vec::new(),
        });
        self.types
            .insert(record.name.text.clone(), Ty::Record(declared.clone()));
        declared
    }

    fn declare_choice(&mut self, choice: &EnumDef) -> Declared {
        let declared = Declared::new(self.choices.len(), &choice.name.text);
        self.choices.push(Choice {
            name: choice.name.text.clone(),
            span: Some(choice.span),
            options: choice
                .variants
                .iter()
                .map(|v| v.name.text.clone())
                .collect(),
            payloads: Vec::new(),
        });
        self.types
            .insert(choice.name.text.clone(), Ty::Choice(declared.clone()));
        declared
    }

    fn register(&mut self, claim: Claim<'p>, diagnostics: &mut Vec<Diagnostic>) {
        match claim {
            Claim::Record(s, declared) => {
                report_repeats(s.fields.iter().map(|(name, _)| name), "field", diagnostics);
                let types = s
                    .fields
                    .iter()
                    .map(|(_, ty)| self.resolve(ty, diagnostics))
                    .collect();
                if let Some(declared) = declared {
                    self.records[declared.position()].types = types;
                }
            }
            Claim::Choice(e, declared) => {
                report_repeats(e.variants.iter().map(|v| &v.name), "option", diagnostics);
                let payloads = e
                    .variants
                    .iter()
                    .map(|v| {
                        v.payload
                            .iter()
                            .map(|t| self.resolve(t, diagnostics))
                            .collect()
                    })
                    .collect();
                if let Some(declared) = declared {
                    self.choices[declared.position()].payloads = payloads;
                }
            }
            Claim::Function(f, owns_name) => {
                report_repeats(f.params.iter().map(|p| &p.name), "parameter", diagnostics);
                let sig = self.signature(f, FunctionId(self.definitions.len()), diagnostics);
                if owns_name {
                    self.functions.insert(f.name.text.clone(), sig.clone());
                }
                self.definitions.push((f, sig));
            }
            Claim::Constant(c, owns_name) => {
                let constant = constant(c, diagnostics);
                if owns_name {
                    self.constants.insert(c.name.text.clone(), constant);
                }
            }
        }
    }

    fn signature(
        &self,
        function: &FnDef,
        id: FunctionId,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> FnSig {
        FnSig {
            id,
            span: function.name.span,
            params: function
                .params
                .iter()
                .map(|p| {
                    let ty = self.resolve_param(&p.ty, diagnostics);
                    let given_by_host = function.name.text == "main";
                    reserve_modes(p, &ty, given_by_host, diagnostics);
                    (p.mode, ty)
                })
                .collect(),
            ret: function
                .ret
                .as_ref()
                .map_or(Ty::Unit, |t| self.resolve(t, diagnostics)),
        }
    }

    pub(crate) fn main(&self, diagnostics: &mut Vec<Diagnostic>) -> Lowered<Entry> {
        let Some(main) = self.functions.get("main") else {
            return Err(reject(
                diagnostics,
                diag(
                    Code::BadMain,
                    Span::file_start(),
                    "a program needs `function main()`",
                ),
            ));
        };
        let mut inputs = Vec::with_capacity(main.params.len());
        for (_, ty) in &main.params {
            let input = match ty {
                Ty::Handle(handle) => Input::Handle(*handle),
                Ty::List(item) if **item == Ty::Str => Input::Arguments,
                unresolved if unresolved.has_failed_part() => continue,
                other => {
                    return Err(bad_main(
                        diagnostics,
                        main.span,
                        format!(
                            "`main` cannot take a {other} parameter; it takes only `Stdin`, `Stdout`, `Stderr`, `Fs` and `List[String]`"
                        ),
                    ));
                }
            };
            if inputs.contains(&input) {
                return Err(reject(
                    diagnostics,
                    diag(
                        Code::InputAskedTwice,
                        main.span,
                        format!("`main` asks for {ty} twice; it may ask for each at most once"),
                    ),
                ));
            }
            inputs.push(input);
        }
        Ok(Entry {
            function: main.id,
            inputs,
        })
    }

    fn resolve_param(&self, written: &TypeExpr, diagnostics: &mut Vec<Diagnostic>) -> Ty {
        match Handle::named(&written.name.text) {
            Some(handle) if written.args.is_empty() => Ty::Handle(handle),
            _ => self.resolve(written, diagnostics),
        }
    }

    pub fn resolve(&self, written: &TypeExpr, diagnostics: &mut Vec<Diagnostic>) -> Ty {
        let args: Vec<Ty> = written
            .args
            .iter()
            .map(|a| self.resolve(a, diagnostics))
            .collect();
        let name = written.name.text.as_str();
        let mut wrong = |message: String| {
            diagnostics.push(diag(Code::UnknownType, written.span, message));
            Ty::Unknown
        };
        if Handle::named(name).is_some() && args.is_empty() {
            diagnostics.push(diag(
                Code::HandleMisused,
                written.span,
                format!(
                    "`{name}` is a handle type; it can only be the type of a function parameter"
                ),
            ));
            return Ty::Unknown;
        }
        match (BuiltinType::named(name), args.as_slice()) {
            (Some(BuiltinType::List), [item]) => Ty::list(item.clone()),
            (Some(BuiltinType::Option), [value]) => Ty::option(value.clone()),
            (Some(BuiltinType::Result), [ok, err]) => Ty::result(ok.clone(), err.clone()),
            (Some(BuiltinType::List | BuiltinType::Option), _) => wrong(format!(
                "`{name}` needs one type argument, as in `{name}[Int]`"
            )),
            (Some(BuiltinType::Result), _) => wrong(format!(
                "`{name}` needs two type arguments, as in `{name}[Int, String]`"
            )),
            (_, [_, ..]) => wrong(format!("`{name}` takes no type arguments")),
            (Some(BuiltinType::Int), []) => Ty::Int,
            (Some(BuiltinType::Float), []) => Ty::Float,
            (Some(BuiltinType::Bool), []) => Ty::Bool,
            (Some(BuiltinType::String), []) => Ty::Str,
            (Some(BuiltinType::Unit), []) => Ty::Unit,
            (None, []) => match self.types.get(name) {
                Some(declared) => declared.clone(),
                None => wrong(format!("unknown type `{name}`")),
            },
        }
    }
}

fn reserve_modes(param: &Param, ty: &Ty, given_by_host: bool, diagnostics: &mut Vec<Diagnostic>) {
    let Some(word) = param.mode.keyword() else {
        return;
    };
    let name = &param.name.text;
    let message = match ty {
        Ty::Handle(handle) => format!(
            "`{name}` is a {} handle, so it takes no `{word}`; modes on handles wait for the effects chapter",
            handle.name()
        ),
        Ty::List(item) if given_by_host && **item == Ty::Str => format!(
            "`{name}` receives the command-line arguments from the host, so it takes no `{word}`"
        ),
        _ => return,
    };
    diagnostics.push(diag(Code::HandleMode, param.span, message));
}

fn bad_main(diagnostics: &mut Vec<Diagnostic>, span: Span, message: String) -> Rejected {
    reject(diagnostics, diag(Code::BadMain, span, message))
}

fn constant(constant: &ConstDef, diagnostics: &mut Vec<Diagnostic>) -> Constant {
    if constant.mutable {
        diagnostics.push(diag(
            Code::GlobalMutableState,
            constant.span,
            format!(
                "`var {}` at the top level is global mutable state; use `let` for a constant",
                constant.name.text
            ),
        ));
    }
    match &constant.value.kind {
        ExprKind::Lit(literal) => Constant {
            ty: Ty::of_literal(literal),
            value: Ok(literal.clone()),
        },
        _ => Constant {
            ty: Ty::Unknown,
            value: Err(reject(
                diagnostics,
                diag(
                    Code::GlobalMutableState,
                    constant.value.span,
                    format!(
                        "the constant `{}` must be a single literal",
                        constant.name.text
                    ),
                ),
            )),
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    Let { keyword: Span },
    Var,
    Param(Mode),
    LoopItem,
    CaseValue,
}

#[derive(Debug, Clone)]
pub struct Local {
    pub name: String,
    pub ty: Ty,
    pub binding: Binding,
    pub span: Span,
    pub sunk_at: Option<Span>,
    pub slot: LocalId,
}

impl Local {
    pub fn mutable(&self) -> bool {
        matches!(
            self.binding,
            Binding::Var | Binding::Param(Mode::Inout | Mode::Sink)
        )
    }
}

#[derive(Debug)]
struct Scope {
    first_slot: usize,
    first_local: usize,
}

#[derive(Debug, Clone, Copy)]
struct Hashed {
    hash: u64,
    earlier: Option<usize>,
}

#[derive(Debug, Default)]
pub struct Locals<S = RandomState> {
    in_scope: Vec<Local>,
    hashed: Vec<Hashed>,
    newest: HashMap<u64, usize>,
    name_hashes: S,
    inner_scopes: Vec<Scope>,
    next_slot: usize,
    slots: usize,
    variables: Vec<Variable>,
}

pub struct LocalMut<'l, S: BuildHasher = RandomState> {
    locals: &'l mut Locals<S>,
    position: usize,
}

impl<S: BuildHasher> Deref for LocalMut<'_, S> {
    type Target = Local;

    fn deref(&self) -> &Local {
        &self.locals.in_scope[self.position]
    }
}

impl<S: BuildHasher> DerefMut for LocalMut<'_, S> {
    fn deref_mut(&mut self) -> &mut Local {
        &mut self.locals.in_scope[self.position]
    }
}

impl<S: BuildHasher> Drop for LocalMut<'_, S> {
    fn drop(&mut self) {
        self.locals.rehash(self.position);
    }
}

impl<S: BuildHasher> Locals<S> {
    pub fn add(&mut self, name: &Ident, ty: Ty, binding: Binding) -> LocalId {
        let slot = LocalId(self.next_slot);
        self.next_slot += 1;
        self.slots = self.slots.max(self.next_slot);
        self.variables.push(Variable {
            name: name.text.clone(),
            ty: ty.clone(),
        });
        let hash = self.name_hashes.hash_one(name.text.as_str());
        let earlier = self.newest.insert(hash, self.in_scope.len());
        self.hashed.push(Hashed { hash, earlier });
        self.in_scope.push(Local {
            name: name.text.clone(),
            ty,
            binding,
            span: name.span,
            sunk_at: None,
            slot,
        });
        slot
    }

    pub fn slots(&self) -> usize {
        self.slots
    }

    pub fn variables(&self) -> &[Variable] {
        &self.variables
    }

    pub fn next_slot(&self) -> usize {
        self.next_slot
    }

    pub fn push_scope(&mut self) {
        self.inner_scopes.push(Scope {
            first_slot: self.next_slot,
            first_local: self.in_scope.len(),
        });
    }

    pub fn pop_scope(&mut self) {
        let Some(scope) = self.inner_scopes.pop() else {
            return;
        };
        self.next_slot = scope.first_slot;
        self.in_scope.truncate(scope.first_local);
        for gone in self.hashed.drain(scope.first_local..).rev() {
            match gone.earlier {
                Some(earlier) => self.newest.insert(gone.hash, earlier),
                None => self.newest.remove(&gone.hash),
            };
        }
    }

    fn chain(&self, hash: u64) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.newest.get(&hash).copied(), |&position| {
            self.hashed[position].earlier
        })
    }

    fn position(&self, name: &str) -> Option<usize> {
        #[cfg(test)]
        tally::lookup_begins();
        self.chain(self.name_hashes.hash_one(name))
            .find(|&position| same_name(&self.in_scope[position], name))
    }

    fn rehash(&mut self, position: usize) {
        let hash = self
            .name_hashes
            .hash_one(self.in_scope[position].name.as_str());
        if hash != self.hashed[position].hash {
            self.unlink(position);
            self.link(position, hash);
        }
    }

    fn unlink(&mut self, position: usize) {
        let Hashed { hash, earlier } = self.hashed[position];
        let later = self
            .chain(hash)
            .find(|&later| self.hashed[later].earlier == Some(position));
        match (later, earlier) {
            (Some(later), _) => self.hashed[later].earlier = earlier,
            (None, Some(earlier)) => {
                self.newest.insert(hash, earlier);
            }
            (None, None) => {
                self.newest.remove(&hash);
            }
        }
    }

    fn link(&mut self, position: usize, hash: u64) {
        let later = self
            .chain(hash)
            .take_while(|&later| later > position)
            .last();
        let earlier = match later {
            Some(later) => self.hashed[later].earlier.replace(position),
            None => self.newest.insert(hash, position),
        };
        self.hashed[position] = Hashed { hash, earlier };
    }

    pub fn lookup(&self, name: &str) -> Option<&Local> {
        self.position(name).map(|position| &self.in_scope[position])
    }

    pub fn lookup_mut(&mut self, name: &str) -> Option<LocalMut<'_, S>> {
        let position = self.position(name)?;
        Some(LocalMut {
            locals: self,
            position,
        })
    }

    pub fn sink_state(&self) -> Vec<Option<Span>> {
        self.in_scope.iter().map(|local| local.sunk_at).collect()
    }

    pub fn restore_sink_state(&mut self, state: &[Option<Span>]) {
        for (local, sunk_at) in self.in_scope.iter_mut().zip(state) {
            local.sunk_at = *sunk_at;
        }
    }

    pub fn declare(&mut self, name: &Ident, ty: Ty, binding: Binding) -> Result<LocalId, Span> {
        if let Some(existing) = self.lookup(&name.text) {
            return Err(existing.span);
        }
        Ok(self.add(name, ty, binding))
    }
}

fn same_name(local: &Local, name: &str) -> bool {
    #[cfg(test)]
    tally::compared();
    local.name == name
}

fn layout(ty: &Ty) -> Layout {
    match ty {
        Ty::Int => Layout::Int,
        Ty::Float => Layout::Float,
        Ty::Bool => Layout::Bool,
        Ty::Str => Layout::Str,
        Ty::Unit => Layout::Unit,
        Ty::Unknown | Ty::Hole => Layout::Unknown,
        Ty::Handle(handle) => Layout::Handle(*handle),
        Ty::List(item) => Layout::List(Box::new(layout(item))),
        Ty::Option(value) => Layout::Option(Box::new(layout(value))),
        Ty::Result(ok, err) => Layout::Result(Box::new(layout(ok)), Box::new(layout(err))),
        Ty::Record(declared) => Layout::Record(declared.position()),
        Ty::Choice(declared) => Layout::Choice(declared.position()),
    }
}

#[cfg(test)]
mod tally {
    use std::cell::Cell;

    #[derive(Clone, Copy, Debug)]
    pub(super) struct Lookups {
        pub(super) made: usize,
        pub(super) most_comparisons: usize,
        comparisons_in_this_one: usize,
    }

    const NONE_YET: Lookups = Lookups {
        made: 0,
        most_comparisons: 0,
        comparisons_in_this_one: 0,
    };

    thread_local! {
        static LOOKUPS: Cell<Lookups> = const { Cell::new(NONE_YET) };
    }

    pub(super) fn lookup_begins() {
        LOOKUPS.with(|lookups| {
            let so_far = lookups.get();
            lookups.set(Lookups {
                made: so_far.made + 1,
                comparisons_in_this_one: 0,
                ..so_far
            });
        });
    }

    pub(super) fn compared() {
        LOOKUPS.with(|lookups| {
            let so_far = lookups.get();
            let in_this_one = so_far.comparisons_in_this_one + 1;
            lookups.set(Lookups {
                most_comparisons: so_far.most_comparisons.max(in_this_one),
                comparisons_in_this_one: in_this_one,
                ..so_far
            });
        });
    }

    pub(super) fn counted<T>(work: impl FnOnce() -> T) -> (T, Lookups) {
        LOOKUPS.set(NONE_YET);
        let done = work();
        (done, LOOKUPS.replace(NONE_YET))
    }
}

#[cfg(test)]
mod tests {
    use std::hash::{BuildHasherDefault, Hasher};
    use std::iter::once;

    use pappaya_diag::Span;
    use pappaya_syntax::ast::Ident;
    use pappaya_syntax::parse;

    use super::{Binding, BuildHasher, Locals, tally};
    use crate::check;
    use crate::types::Ty;

    #[derive(Default)]
    struct ByLength(u64);

    impl Hasher for ByLength {
        fn finish(&self) -> u64 {
            self.0
        }

        fn write(&mut self, bytes: &[u8]) {
            self.0 += bytes.len() as u64;
        }
    }

    type SameLengthsCollide = BuildHasherDefault<ByLength>;

    fn locals_each_read_once(count: usize) -> String {
        let declared = (0..count).map(|n| format!("    let v{n} = 0;\n"));
        let read = (0..count).map(|n| format!("    v{n};\n"));
        once("function main() {\n".to_string())
            .chain(declared)
            .chain(read)
            .chain(once("}\n".to_string()))
            .collect()
    }

    fn declared<S: BuildHasher>(locals: &mut Locals<S>, name: &str) {
        let name = Ident {
            text: name.to_string(),
            span: Span::file_start(),
        };
        locals
            .declare(&name, Ty::Int, Binding::Var)
            .expect("the name is not in scope yet");
    }

    fn slot_of<S: BuildHasher>(locals: &Locals<S>, name: &str) -> Option<usize> {
        locals.lookup(name).map(|local| local.slot.0)
    }

    #[test]
    fn each_lookup_compares_at_most_two_names_at_100_000_and_200_000_locals() {
        for count in [100_000, 200_000] {
            let program = parse(&locals_each_read_once(count)).expect("the program parses");
            let (checked, lookups) = tally::counted(|| check(&program));
            assert!(checked.is_ok(), "{count} locals: {:?}", checked.err());
            assert_eq!(lookups.made, 2 * count, "{count} locals: {lookups:?}");
            assert!(
                (1..3).contains(&lookups.most_comparisons),
                "{count} locals: {lookups:?}"
            );
        }
    }

    #[test]
    fn a_local_renamed_through_lookup_mut_is_found_by_its_new_name_only() {
        let mut locals: Locals = Locals::default();
        declared(&mut locals, "x");
        declared(&mut locals, "z");
        locals.lookup_mut("x").expect("x is in scope").name = "y".to_string();
        assert_eq!(slot_of(&locals, "x"), None);
        assert_eq!(slot_of(&locals, "y"), Some(0));
        assert_eq!(slot_of(&locals, "z"), Some(1));
    }

    #[test]
    fn names_whose_hashes_collide_are_told_apart_and_survive_a_rename_and_a_pop() {
        let mut locals: Locals<SameLengthsCollide> = Locals::default();
        declared(&mut locals, "x");
        declared(&mut locals, "ab");
        locals.push_scope();
        declared(&mut locals, "y");
        declared(&mut locals, "cd");
        let (found, lookups) = tally::counted(|| slot_of(&locals, "x"));
        assert_eq!(found, Some(0));
        assert_eq!(lookups.most_comparisons, 2, "{lookups:?}");
        locals.lookup_mut("x").expect("x is in scope").name = "pq".to_string();
        assert_eq!(slot_of(&locals, "x"), None);
        assert_eq!(slot_of(&locals, "pq"), Some(0));
        assert_eq!(slot_of(&locals, "ab"), Some(1));
        assert_eq!(slot_of(&locals, "y"), Some(2));
        assert_eq!(slot_of(&locals, "cd"), Some(3));
        locals.pop_scope();
        assert_eq!(slot_of(&locals, "pq"), Some(0));
        assert_eq!(slot_of(&locals, "ab"), Some(1));
        assert_eq!(slot_of(&locals, "y"), None);
        assert_eq!(slot_of(&locals, "cd"), None);
        declared(&mut locals, "y");
        assert_eq!(slot_of(&locals, "y"), Some(2));
    }
}
