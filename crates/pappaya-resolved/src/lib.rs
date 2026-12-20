mod spans;
pub mod types;
mod wellformed;

use std::collections::HashSet;
use std::ops::{Deref, Range};
use std::sync::Arc;

use pappaya_diag::Span;
use pappaya_syntax::deep;

pub use pappaya_syntax::ast::{Arith, Compare, Equality, Lit, Logic, Mode, Wrapper};
pub use types::{Choice, Declared, Record, Ty};
pub use wellformed::Malformed;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FunctionId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocalId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Handle {
    Stdin,
    Stdout,
    Stderr,
    Fs,
}

impl Handle {
    pub const ALL: [Handle; 4] = [Handle::Stdin, Handle::Stdout, Handle::Stderr, Handle::Fs];

    pub fn name(self) -> &'static str {
        match self {
            Handle::Stdin => "Stdin",
            Handle::Stdout => "Stdout",
            Handle::Stderr => "Stderr",
            Handle::Fs => "Fs",
        }
    }

    pub fn named(name: &str) -> Option<Handle> {
        Self::ALL.into_iter().find(|handle| handle.name() == name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Input {
    Handle(Handle),
    Arguments,
}

pub const IO_ERROR: &str = "IoError";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoFailure {
    NotFound,
    Denied,
    NotText,
    Failed,
}

impl IoFailure {
    pub const ALL: [IoFailure; 4] = [
        IoFailure::NotFound,
        IoFailure::Denied,
        IoFailure::NotText,
        IoFailure::Failed,
    ];

    pub fn name(self) -> &'static str {
        match self {
            IoFailure::NotFound => "NotFound",
            IoFailure::Denied => "Denied",
            IoFailure::NotText => "NotText",
            IoFailure::Failed => "Failed",
        }
    }

    pub fn option(self) -> usize {
        match self {
            IoFailure::NotFound => 0,
            IoFailure::Denied => 1,
            IoFailure::NotText => 2,
            IoFailure::Failed => 3,
        }
    }

    pub fn shape() -> ChoiceShape {
        let layouts = Layouts {
            records: Vec::new(),
            choices: vec![ChoiceLayout {
                name: IO_ERROR.to_string(),
                options: Self::ALL
                    .iter()
                    .map(|failure| (failure.name().to_string(), vec![Layout::Str]))
                    .collect(),
            }],
        };
        let (_, choices) = layouts
            .seal()
            .expect("the IoError layout names no other type");
        choices
            .into_iter()
            .next()
            .expect("the IoError layout holds one choice")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub function: FunctionId,
    pub inputs: Vec<Input>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    functions: Vec<Function>,
    entry: Entry,
    io_error: Arc<ChoiceShape>,
    records: Vec<Record>,
    choices: Vec<Choice>,
}

impl Program {
    pub fn new(
        functions: Vec<Function>,
        entry: Entry,
        io_error: Arc<ChoiceShape>,
        (records, choices): (Vec<Record>, Vec<Choice>),
    ) -> Result<Program, Malformed> {
        let program = Program {
            functions,
            entry,
            io_error,
            records,
            choices,
        };
        wellformed::wellformed(&program)?;
        Ok(program)
    }

    pub fn records(&self) -> &[Record] {
        &self.records
    }

    pub fn choices(&self) -> &[Choice] {
        &self.choices
    }

    pub fn record(&self, declared: &Declared) -> &Record {
        &self.records[declared.position]
    }

    pub fn choice(&self, declared: &Declared) -> &Choice {
        &self.choices[declared.position]
    }

    pub fn is_io_error(&self, declared: &Declared) -> bool {
        self.is_io_error_at(declared.position)
    }

    pub fn is_io_error_at(&self, position: usize) -> bool {
        self.choices[position].name == IO_ERROR
    }

    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    pub fn main(&self) -> FunctionId {
        self.entry.function
    }

    pub fn inputs(&self) -> &[Input] {
        &self.entry.inputs
    }

    pub fn io_error(&self) -> &Arc<ChoiceShape> {
        &self.io_error
    }

    pub fn function(&self, id: FunctionId) -> &Function {
        &self.functions[id.0]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub name: String,
    pub span: Span,
    pub params: usize,
    pub modes: Vec<Mode>,
    pub ret: Ty,
    pub locals: usize,
    pub variables: Vec<Variable>,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub name: String,
    pub ty: Ty,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Block {
    pub statements: Vec<Stmt>,
    pub locals: Range<usize>,
}

impl Deref for Block {
    type Target = [Stmt];

    fn deref(&self) -> &[Stmt] {
        &self.statements
    }
}

impl<'b> IntoIterator for &'b Block {
    type Item = &'b Stmt;
    type IntoIter = std::slice::Iter<'b, Stmt>;

    fn into_iter(self) -> Self::IntoIter {
        self.statements.iter()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Let {
        local: LocalId,
        value: Expr,
    },
    Assign {
        target: Place,
        value: Expr,
    },
    Return {
        value: Option<Expr>,
        span: Span,
    },
    If {
        arms: Vec<(Expr, Block)>,
        otherwise: Block,
        otherwise_at: Option<Span>,
    },
    While {
        condition: Expr,
        body: Block,
    },
    For {
        item: LocalId,
        list: Expr,
        body: Block,
    },
    Match {
        scrutinee: Expr,
        cases: Vec<Case>,
    },
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    pub pattern: Pattern,
    pub locals: Range<usize>,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    Wildcard,
    Literal(Lit),
    None,
    Wrapped {
        wrapper: Wrapper,
        bind: Option<LocalId>,
    },
    Variant {
        declared: Declared,
        option: usize,
        binds: Vec<Option<LocalId>>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
    pub ty: Ty,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Literal(Lit),
    Local(LocalId),
    Negate(Number, Box<Expr>),
    Not(Box<Expr>),
    Binary {
        operation: Operation,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Field {
        record: Box<Expr>,
        declared: Declared,
        field: usize,
    },
    Index {
        list: Box<Expr>,
        index: Box<Expr>,
    },
    Try(Box<Expr>),
    Call {
        callee: Callee,
        args: Vec<Arg>,
    },
    Record {
        shape: Arc<RecordShape>,
        declared: Declared,
        fields: Vec<(usize, Expr)>,
    },
    None,
    Wrapped {
        wrapper: Wrapper,
        value: Box<Expr>,
    },
    Variant {
        shape: Arc<ChoiceShape>,
        declared: Declared,
        option: usize,
        values: Vec<Expr>,
    },
    List(Vec<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Number {
    Int,
    Float,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    IntArith(Arith),
    FloatArith(FloatArith),
    Concat,
    Compare(Compare, Ordered),
    Equality(Equality),
    Logic(Logic),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatArith {
    Add,
    Sub,
    Mul,
    Div,
}

impl FloatArith {
    pub fn of(op: Arith) -> Option<FloatArith> {
        match op {
            Arith::Add => Some(FloatArith::Add),
            Arith::Sub => Some(FloatArith::Sub),
            Arith::Mul => Some(FloatArith::Mul),
            Arith::Div => Some(FloatArith::Div),
            Arith::Rem => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ordered {
    Int,
    Float,
    Str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Callee {
    Function(FunctionId),
    Builtin(Builtin),
}

macro_rules! builtins {
    ($($name:ident),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Builtin {
            $($name),+
        }

        impl Builtin {
            pub const ALL: [Builtin; [$(stringify!($name)),+].len()] = [$(Builtin::$name),+];
        }
    };
}

builtins! {
    TextLength,
    ListLength,
    Chars,
    SplitWords,
    Split,
    Join,
    Contains,
    StartsWith,
    Substring,
    ToLower,
    Trim,
    IsDigit,
    ParseInt,
    ToString,
    Push,
    Get,
    CheckedAdd,
    CheckedSub,
    CheckedMul,
    Min,
    Max,
    Abs,
    Clamp,
    ReadLine,
    ReadAll,
    Print,
    Write,
    ReadFile,
    WriteFile,
    RenameFile,
}

impl Builtin {
    pub fn arity(self) -> usize {
        match self {
            Builtin::TextLength
            | Builtin::ListLength
            | Builtin::Chars
            | Builtin::SplitWords
            | Builtin::ToLower
            | Builtin::Trim
            | Builtin::IsDigit
            | Builtin::ParseInt
            | Builtin::ToString
            | Builtin::Abs
            | Builtin::ReadLine
            | Builtin::ReadAll => 1,
            Builtin::Split
            | Builtin::Join
            | Builtin::Contains
            | Builtin::StartsWith
            | Builtin::Push
            | Builtin::Get
            | Builtin::CheckedAdd
            | Builtin::CheckedSub
            | Builtin::CheckedMul
            | Builtin::Min
            | Builtin::Max
            | Builtin::Print
            | Builtin::Write
            | Builtin::ReadFile => 2,
            Builtin::Substring | Builtin::Clamp | Builtin::WriteFile | Builtin::RenameFile => 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Value(Expr),
    Inout(Place),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub root: LocalId,
    pub steps: Vec<Step>,
}

impl Place {
    pub fn of(expr: Expr) -> Option<Place> {
        let mut steps = Vec::new();
        let mut current = expr;
        loop {
            match current.kind {
                ExprKind::Local(root) => {
                    steps.reverse();
                    return Some(Place { root, steps });
                }
                ExprKind::Field {
                    record,
                    declared,
                    field,
                } => {
                    steps.push(Step::Field(declared, field));
                    current = *record;
                }
                ExprKind::Index { list, index } => {
                    steps.push(Step::Index(*index));
                    current = *list;
                }
                _ => return None,
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Field(Declared, usize),
    Index(Expr),
}

#[derive(Debug, Clone)]
pub struct RecordShape {
    layouts: Arc<Layouts>,
    position: usize,
}

impl RecordShape {
    fn layout(&self) -> &RecordLayout {
        &self.layouts.records[self.position]
    }

    pub fn name(&self) -> &str {
        &self.layout().name
    }

    pub fn fields(&self) -> impl ExactSizeIterator<Item = &str> {
        self.layout().fields.iter().map(|(name, _)| name.as_str())
    }

    pub fn same_type(&self, other: &RecordShape, proven: &mut SameTypes) -> bool {
        proven.check(&self.layouts, &other.layouts, |matching| {
            matching.records(self.position, other.position)
        })
    }
}

impl PartialEq for RecordShape {
    fn eq(&self, other: &Self) -> bool {
        self.same_type(other, &mut SameTypes::default())
    }
}

impl Eq for RecordShape {}

#[derive(Debug, Clone)]
pub struct ChoiceShape {
    layouts: Arc<Layouts>,
    position: usize,
}

impl ChoiceShape {
    fn layout(&self) -> &ChoiceLayout {
        &self.layouts.choices[self.position]
    }

    pub fn name(&self) -> &str {
        &self.layout().name
    }

    pub fn options(&self) -> impl ExactSizeIterator<Item = &str> {
        self.layout().options.iter().map(|(name, _)| name.as_str())
    }

    pub fn option(&self, position: usize) -> Option<&str> {
        self.layout()
            .options
            .get(position)
            .map(|(name, _)| name.as_str())
    }

    pub fn same_type(&self, other: &ChoiceShape, proven: &mut SameTypes) -> bool {
        proven.check(&self.layouts, &other.layouts, |matching| {
            matching.choices(self.position, other.position)
        })
    }
}

impl PartialEq for ChoiceShape {
    fn eq(&self, other: &Self) -> bool {
        self.same_type(other, &mut SameTypes::default())
    }
}

impl Eq for ChoiceShape {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layout {
    Int,
    Float,
    Bool,
    Str,
    Unit,
    Unknown,
    Handle(Handle),
    List(Box<Layout>),
    Option(Box<Layout>),
    Result(Box<Layout>, Box<Layout>),
    Record(usize),
    Choice(usize),
}

#[derive(Debug, Default)]
pub struct Layouts {
    pub records: Vec<RecordLayout>,
    pub choices: Vec<ChoiceLayout>,
}

impl Layouts {
    pub fn seal(self) -> Result<(Vec<RecordShape>, Vec<ChoiceShape>), Malformed> {
        if let Some(problem) = self.out_of_range() {
            return Err(Malformed {
                function: None,
                problem,
            });
        }
        let layouts = Arc::new(self);
        let records = (0..layouts.records.len())
            .map(|position| RecordShape {
                layouts: Arc::clone(&layouts),
                position,
            })
            .collect();
        let choices = (0..layouts.choices.len())
            .map(|position| ChoiceShape {
                layouts: Arc::clone(&layouts),
                position,
            })
            .collect();
        Ok((records, choices))
    }

    fn out_of_range(&self) -> Option<String> {
        for record in &self.records {
            for (field, layout) in &record.fields {
                if let Some(missing) = self.missing(layout) {
                    return Some(format!(
                        "record `{}` field `{field}` names {missing}",
                        record.name
                    ));
                }
            }
        }
        for choice in &self.choices {
            for (option, payload) in &choice.options {
                for (position, layout) in payload.iter().enumerate() {
                    if let Some(missing) = self.missing(layout) {
                        return Some(format!(
                            "choice `{}` option `{option}` value {position} names {missing}",
                            choice.name
                        ));
                    }
                }
            }
        }
        None
    }

    fn missing(&self, layout: &Layout) -> Option<String> {
        deep(|| match layout {
            Layout::List(inner) | Layout::Option(inner) => self.missing(inner),
            Layout::Result(ok, err) => self.missing(ok).or_else(|| self.missing(err)),
            Layout::Record(position) => (*position >= self.records.len())
                .then(|| format!("record {position} of {}", self.records.len())),
            Layout::Choice(position) => (*position >= self.choices.len())
                .then(|| format!("choice {position} of {}", self.choices.len())),
            Layout::Int
            | Layout::Float
            | Layout::Bool
            | Layout::Str
            | Layout::Unit
            | Layout::Unknown
            | Layout::Handle(_) => None,
        })
    }
}

#[derive(Debug)]
pub struct RecordLayout {
    pub name: String,
    pub fields: Vec<(String, Layout)>,
}

#[derive(Debug)]
pub struct ChoiceLayout {
    pub name: String,
    pub options: Vec<(String, Vec<Layout>)>,
}

type Pair = (bool, usize, usize);

#[derive(Debug, Default)]
pub struct SameTypes {
    proven: Vec<Proven>,
}

#[derive(Debug)]
struct Proven {
    layouts: (Arc<Layouts>, Arc<Layouts>),
    pairs: HashSet<Pair>,
}

impl SameTypes {
    fn check(
        &mut self,
        left: &Arc<Layouts>,
        right: &Arc<Layouts>,
        compare: impl FnOnce(&mut Matching<'_>) -> bool,
    ) -> bool {
        let found = self.proven.iter().position(|proven| {
            Arc::ptr_eq(&proven.layouts.0, left) && Arc::ptr_eq(&proven.layouts.1, right)
        });
        let none_yet = HashSet::new();
        let mut matching = Matching {
            left,
            right,
            proven: found.map_or(&none_yet, |at| &self.proven[at].pairs),
            assumed: HashSet::new(),
        };
        let same = compare(&mut matching);
        let assumed = matching.assumed;
        match (same, found) {
            (false, _) => {}
            (true, Some(at)) => self.proven[at].pairs.extend(assumed),
            (true, None) => self.proven.push(Proven {
                layouts: (Arc::clone(left), Arc::clone(right)),
                pairs: assumed,
            }),
        }
        same
    }
}

struct Matching<'l> {
    left: &'l Layouts,
    right: &'l Layouts,
    proven: &'l HashSet<Pair>,
    assumed: HashSet<Pair>,
}

impl<'l> Matching<'l> {
    fn records(&mut self, left: usize, right: usize) -> bool {
        if self.proven.contains(&(true, left, right)) || !self.assumed.insert((true, left, right)) {
            return true;
        }
        let (record, other) = (&self.left.records[left], &self.right.records[right]);
        let (fields, other_fields) = (&record.fields, &other.fields);
        record.name == other.name
            && fields.len() == other_fields.len()
            && fields.iter().zip(other_fields).all(
                |((field, layout), (other_field, other_layout))| {
                    field == other_field && self.layouts(layout, other_layout)
                },
            )
    }

    fn choices(&mut self, left: usize, right: usize) -> bool {
        if self.proven.contains(&(false, left, right)) || !self.assumed.insert((false, left, right))
        {
            return true;
        }
        let (choice, other) = (&self.left.choices[left], &self.right.choices[right]);
        let (options, other_options) = (&choice.options, &other.options);
        choice.name == other.name
            && options.len() == other_options.len()
            && options.iter().zip(other_options).all(
                |((option, payload), (other_option, other_payload))| {
                    option == other_option
                        && payload.len() == other_payload.len()
                        && payload
                            .iter()
                            .zip(other_payload)
                            .all(|(layout, other_layout)| self.layouts(layout, other_layout))
                },
            )
    }

    fn layouts(&mut self, left: &Layout, right: &Layout) -> bool {
        deep(|| match (left, right) {
            (Layout::List(left), Layout::List(right))
            | (Layout::Option(left), Layout::Option(right)) => self.layouts(left, right),
            (Layout::Result(ok, err), Layout::Result(other_ok, other_err)) => {
                self.layouts(ok, other_ok) && self.layouts(err, other_err)
            }
            (Layout::Record(left), Layout::Record(right)) => self.records(*left, *right),
            (Layout::Choice(left), Layout::Choice(right)) => self.choices(*left, *right),
            (
                Layout::List(_)
                | Layout::Option(_)
                | Layout::Result(..)
                | Layout::Record(_)
                | Layout::Choice(_),
                _,
            ) => false,
            (leaf, other_leaf) => leaf == other_leaf,
        })
    }
}
