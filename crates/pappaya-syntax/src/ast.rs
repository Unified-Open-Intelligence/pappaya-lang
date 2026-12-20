use pappaya_diag::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Ident {
    pub text: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Struct(StructDef),
    Enum(EnumDef),
    Function(FnDef),
    Const(ConstDef),
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructDef {
    pub name: Ident,
    pub fields: Vec<(Ident, TypeExpr)>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumDef {
    pub name: Ident,
    pub variants: Vec<VariantDef>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariantDef {
    pub name: Ident,
    pub payload: Vec<TypeExpr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FnDef {
    pub name: Ident,
    pub params: Vec<Param>,
    pub ret: Option<TypeExpr>,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Read,
    Inout,
    Sink,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    Inout,
    Sink,
}

impl Marker {
    pub fn keyword(self) -> &'static str {
        match self {
            Marker::Inout => "inout",
            Marker::Sink => "sink",
        }
    }
}

impl Mode {
    pub fn marker(self) -> Option<Marker> {
        match self {
            Mode::Read => None,
            Mode::Inout => Some(Marker::Inout),
            Mode::Sink => Some(Marker::Sink),
        }
    }

    pub fn keyword(self) -> Option<&'static str> {
        self.marker().map(Marker::keyword)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub mode: Mode,
    pub name: Ident,
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConstDef {
    pub mutable: bool,
    pub name: Ident,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeExpr {
    pub name: Ident,
    pub args: Vec<TypeExpr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    Let {
        keyword: Span,
        mutable: bool,
        name: Ident,
        ty: Option<TypeExpr>,
        value: Expr,
    },
    Assign {
        target: Expr,
        value: Expr,
    },
    Return(Option<Expr>),
    If {
        arms: Vec<(Expr, Block)>,
        otherwise: Option<Block>,
    },
    While {
        cond: Expr,
        body: Block,
    },
    For {
        var: Ident,
        iter: Expr,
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
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    Wildcard(Span),
    Literal(Lit, Span),
    None(Span),
    Wrapped {
        wrapper: Wrapper,
        bind: Option<Ident>,
        span: Span,
    },
    Variant {
        choice: Ident,
        option: Ident,
        binds: Vec<Option<Ident>>,
        span: Span,
    },
}

pub const NONE: &str = "None";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Wrapper {
    Some,
    Ok,
    Err,
}

impl Wrapper {
    pub const ALL: [Wrapper; 3] = [Wrapper::Some, Wrapper::Ok, Wrapper::Err];

    pub fn name(self) -> &'static str {
        match self {
            Wrapper::Some => "Some",
            Wrapper::Ok => "Ok",
            Wrapper::Err => "Err",
        }
    }

    pub fn named(name: &str) -> Option<Wrapper> {
        Wrapper::ALL
            .into_iter()
            .find(|wrapper| wrapper.name() == name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Logic(Logic),
    Equality(Equality),
    Compare(Compare),
    Arith(Arith),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Logic {
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Equality {
    Eq,
    Ne,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compare {
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

impl UnOp {
    pub fn keyword(self) -> &'static str {
        match self {
            UnOp::Neg => "-",
            UnOp::Not => "not",
        }
    }
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Logic(op) => op.symbol(),
            BinOp::Equality(op) => op.symbol(),
            BinOp::Compare(op) => op.symbol(),
            BinOp::Arith(op) => op.symbol(),
        }
    }
}

impl Logic {
    pub fn symbol(self) -> &'static str {
        match self {
            Logic::And => "and",
            Logic::Or => "or",
        }
    }
}

impl Equality {
    pub fn symbol(self) -> &'static str {
        match self {
            Equality::Eq => "==",
            Equality::Ne => "!=",
        }
    }
}

impl Compare {
    pub fn symbol(self) -> &'static str {
        match self {
            Compare::Lt => "<",
            Compare::Le => "<=",
            Compare::Gt => ">",
            Compare::Ge => ">=",
        }
    }
}

impl Arith {
    pub fn symbol(self) -> &'static str {
        match self {
            Arith::Add => "+",
            Arith::Sub => "-",
            Arith::Mul => "*",
            Arith::Div => "/",
            Arith::Rem => "%",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Lit(Lit),
    Name(Ident),
    Constant(Ident),
    Unary {
        op: UnOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Field {
        base: Box<Expr>,
        name: Ident,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Try(Box<Expr>),
    Call {
        callee: Ident,
        args: Vec<Arg>,
    },
    Record {
        name: Ident,
        fields: Vec<(Ident, Expr)>,
    },
    None,
    Wrapped {
        wrapper: Wrapper,
        value: Box<Expr>,
    },
    Variant {
        choice: Ident,
        option: Ident,
        args: Vec<Expr>,
    },
    List(Vec<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arg {
    pub mode: Mode,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Lit {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Unit,
}
