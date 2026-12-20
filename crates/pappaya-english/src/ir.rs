#[derive(Debug, Clone, PartialEq)]
pub enum KindIr {
    Number,
    Decimal,
    Text,
    Bool,
    Nothing,
    IoError,
    Defined(String),
    List(Box<KindIr>),
    Optional(Box<KindIr>),
    Result(Box<KindIr>, Box<KindIr>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ProcRef {
    User(String),
    Builtin(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Followed,
    Plus,
    Minus,
    Times,
    Divided,
    DividedDropping,
    Remainder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmp {
    Gt,
    Lt,
    Ge,
    Le,
    Eq,
    Ne,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Int(i64),
    Float(f64),
    Text(String),
    Bool(bool),
    Nothing,
    Local(String),
    Constant(String),
    Option {
        kind: String,
        option: String,
        args: Vec<Val>,
    },
    It,
    Arguments,
    AsText(Box<Val>),
    ItemsIn(Box<Val>, WrittenAt),
    CharactersIn(Box<Val>, WrittenAt),
    Op(Op, Box<Val>, Box<Val>, Sides),
    Negative(Box<Val>),
    Field(Box<Val>, String),
    Item(Box<Val>, Box<Val>),
    Part(Box<Val>, Box<Val>, Box<Val>),
    NumberWritten(Box<Val>),
    New {
        kind: String,
        fields: Vec<(String, Val)>,
    },
    Some(Box<Val>),
    NoValue,
    Success(Option<Box<Val>>),
    Failure(Box<Val>),
    Whether(Box<Cond>),
    ResultOf(ProcRef, Vec<Val>, WrittenAt),
    StoppingResultOf(ProcRef, Vec<Val>),
    OutcomeOf(ProcRef, Vec<Val>),
    SuccessOf(Box<Val>),
    List(Vec<Val>),
    EmptyList(Option<KindIr>),
    NextLine,
    RestOfInput,
    Contents(Box<Val>),
    OutcomeOfWriting(Box<Val>, Box<Val>),
    OutcomeOfRenaming(Box<Val>, Box<Val>),
    OutcomeOfSaying {
        value: Box<Val>,
        error: bool,
        no_end: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Test {
    Contains,
    StartsWith,
    IsDigit,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct WrittenAt(pub Option<(usize, usize)>);

impl PartialEq for WrittenAt {
    fn eq(&self, _: &WrittenAt) -> bool {
        true
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sides {
    pub left: WrittenAt,
    pub right: WrittenAt,
}

#[derive(Debug, Clone, Copy)]
pub struct Contradicted {
    pub words: (usize, usize),
    pub bound: (usize, usize),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct NoteAt(pub Option<Contradicted>);

impl PartialEq for NoteAt {
    fn eq(&self, _: &NoteAt) -> bool {
        true
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cond {
    Compare(Cmp, Val, Val, NoteAt),
    Adjective(String, Val),
    Test(Test, Vec<Val>),
    Value(Val),
    Not(Box<Cond>),
    Lit(bool),
    And(Box<Cond>, Box<Cond>, WrittenAt),
    Or(Box<Cond>, Box<Cond>, WrittenAt),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Bound {
    pub strict: String,
    pub quoted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pat {
    Int(i64),
    Float(f64),
    Text(String),
    Bool(bool),
    Option {
        kind: String,
        option: String,
        binds: Vec<Option<Bound>>,
    },
    Some(Option<Bound>),
    NoValue,
    Success(Option<Bound>),
    Failure(Option<Bound>),
    Anything,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    pub sentence: usize,
    pub pattern: Pat,
    pub body: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arm {
    pub sentence: usize,
    pub cond: Cond,
    pub body: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Let {
        mutable: bool,
        name: Bound,
        kind: Option<KindIr>,
        value: Val,
    },
    NumberOr {
        mutable: bool,
        name: Bound,
        kind: Option<KindIr>,
        text: Val,
        fallback: Val,
    },
    Set {
        place: Val,
        value: Val,
    },
    Add {
        value: Val,
        place: Val,
    },
    ForEach {
        item: Bound,
        list: Val,
        body: Vec<Node>,
    },
    Count {
        counter: Bound,
        from: Val,
        to: Val,
        body: Vec<Node>,
    },
    While {
        cond: Cond,
        body: Vec<Node>,
    },
    If {
        arms: Vec<Arm>,
        otherwise: Option<(usize, Vec<Node>)>,
    },
    Depending {
        value: Val,
        cases: Vec<Case>,
    },
    Call {
        proc: ProcRef,
        args: Vec<Val>,
    },
    WorkOut(Val),
    Stop,
    GiveBack {
        value: Val,
        bracketed_failure: bool,
    },
    DoNothing,
    Say {
        value: Val,
        error: bool,
        no_end: bool,
    },
    Ask {
        prompt: String,
        name: Bound,
    },
    ReadLine {
        name: Bound,
    },
    ReadRest {
        name: Bound,
    },
    ReadFile {
        file: Val,
        name: Bound,
    },
    WriteFile {
        value: Val,
        file: Val,
    },
    RenameFile {
        from: Val,
        to: Val,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub sentence: usize,
    pub stmt: Stmt,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub quoted: bool,
    pub kind: KindIr,
    pub changed: bool,
    pub taken: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Procedure {
    pub sentence: usize,
    pub name: String,
    pub params: Vec<Param>,
    pub giving: Option<KindIr>,
    pub body: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Adjective {
    pub sentence: usize,
    pub name: String,
    pub kind: KindIr,
    pub cond: Cond,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub sentence: usize,
    pub name: String,
    pub options: Vec<(String, Vec<KindIr>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub sentence: usize,
    pub name: String,
    pub fields: Vec<(String, KindIr)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Constant {
    pub sentence: usize,
    pub name: String,
    pub value: Val,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Program {
    pub choices: Vec<Choice>,
    pub records: Vec<Record>,
    pub constants: Vec<Constant>,
    pub adjectives: Vec<Adjective>,
    pub procedures: Vec<Procedure>,
    pub gives_back: Option<(usize, KindIr)>,
    pub main: Vec<Node>,
    pub kind_words: crate::ty::KindWords,
}
