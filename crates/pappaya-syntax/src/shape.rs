use pappaya_diag::Span;

use crate::ast::*;
use crate::nesting::deep;

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub tree: Program,
    pub float_bits: Vec<u64>,
}

pub fn shape(program: &Program) -> Shape {
    let mut erased = Respanner::new(|_| Span::default());
    let tree = erased.program(program);
    Shape {
        tree,
        float_bits: erased.float_bits,
    }
}

pub fn respanned(program: &Program, each: impl FnMut(Span) -> Span) -> Program {
    Respanner::new(each).program(program)
}

pub fn spans_of(program: &Program) -> Vec<Span> {
    let mut spans = Vec::new();
    Respanner::new(|span| {
        spans.push(span);
        span
    })
    .program(program);
    spans
}

struct Respanner<F> {
    each: F,
    float_bits: Vec<u64>,
}

impl<F: FnMut(Span) -> Span> Respanner<F> {
    fn new(each: F) -> Respanner<F> {
        Respanner {
            each,
            float_bits: Vec::new(),
        }
    }

    fn span(&mut self, span: Span) -> Span {
        (self.each)(span)
    }

    fn program(&mut self, program: &Program) -> Program {
        let Program { items } = program;
        Program {
            items: items.iter().map(|item| self.item(item)).collect(),
        }
    }

    fn item(&mut self, item: &Item) -> Item {
        match item {
            Item::Struct(record) => Item::Struct(self.struct_def(record)),
            Item::Enum(choice) => Item::Enum(self.enum_def(choice)),
            Item::Function(function) => Item::Function(self.fn_def(function)),
            Item::Const(constant) => Item::Const(self.const_def(constant)),
        }
    }

    fn fn_def(&mut self, function: &FnDef) -> FnDef {
        let FnDef {
            name,
            params,
            ret,
            body,
            span,
        } = function;
        FnDef {
            name: self.ident(name),
            params: params.iter().map(|param| self.param(param)).collect(),
            ret: ret.as_ref().map(|ty| self.type_expr(ty)),
            body: self.block(body),
            span: self.span(*span),
        }
    }

    fn const_def(&mut self, constant: &ConstDef) -> ConstDef {
        let ConstDef {
            mutable,
            name,
            value,
            span,
        } = constant;
        ConstDef {
            mutable: *mutable,
            name: self.ident(name),
            value: self.expr(value),
            span: self.span(*span),
        }
    }

    fn block(&mut self, block: &Block) -> Block {
        let Block { stmts, span } = block;
        Block {
            stmts: stmts.iter().map(|stmt| self.stmt(stmt)).collect(),
            span: self.span(*span),
        }
    }

    fn stmt(&mut self, stmt: &Stmt) -> Stmt {
        let Stmt { kind, span } = stmt;
        Stmt {
            kind: deep(|| self.stmt_kind(kind)),
            span: self.span(*span),
        }
    }

    fn stmt_kind(&mut self, kind: &StmtKind) -> StmtKind {
        match kind {
            StmtKind::Let {
                keyword,
                mutable,
                name,
                ty,
                value,
            } => StmtKind::Let {
                keyword: self.span(*keyword),
                mutable: *mutable,
                name: self.ident(name),
                ty: ty.as_ref().map(|ty| self.type_expr(ty)),
                value: self.expr(value),
            },
            StmtKind::Assign { target, value } => StmtKind::Assign {
                target: self.expr(target),
                value: self.expr(value),
            },
            StmtKind::Return(value) => StmtKind::Return(value.as_ref().map(|v| self.expr(v))),
            StmtKind::If { arms, otherwise } => StmtKind::If {
                arms: arms
                    .iter()
                    .map(|(condition, body)| (self.expr(condition), self.block(body)))
                    .collect(),
                otherwise: otherwise.as_ref().map(|body| self.block(body)),
            },
            StmtKind::While { cond, body } => StmtKind::While {
                cond: self.expr(cond),
                body: self.block(body),
            },
            StmtKind::For { var, iter, body } => StmtKind::For {
                var: self.ident(var),
                iter: self.expr(iter),
                body: self.block(body),
            },
            StmtKind::Match { scrutinee, cases } => StmtKind::Match {
                scrutinee: self.expr(scrutinee),
                cases: cases.iter().map(|case| self.case(case)).collect(),
            },
            StmtKind::Expr(value) => StmtKind::Expr(self.expr(value)),
        }
    }

    fn case(&mut self, case: &Case) -> Case {
        let Case {
            pattern,
            body,
            span,
        } = case;
        Case {
            pattern: self.pattern(pattern),
            body: self.block(body),
            span: self.span(*span),
        }
    }

    fn pattern(&mut self, pattern: &Pattern) -> Pattern {
        match pattern {
            Pattern::Wildcard(span) => Pattern::Wildcard(self.span(*span)),
            Pattern::Literal(value, span) => Pattern::Literal(self.lit(value), self.span(*span)),
            Pattern::None(span) => Pattern::None(self.span(*span)),
            Pattern::Wrapped {
                wrapper,
                bind,
                span,
            } => Pattern::Wrapped {
                wrapper: *wrapper,
                bind: bind.as_ref().map(|name| self.ident(name)),
                span: self.span(*span),
            },
            Pattern::Variant {
                choice,
                option,
                binds,
                span,
            } => Pattern::Variant {
                choice: self.ident(choice),
                option: self.ident(option),
                binds: binds
                    .iter()
                    .map(|bind| bind.as_ref().map(|name| self.ident(name)))
                    .collect(),
                span: self.span(*span),
            },
        }
    }

    fn expr(&mut self, expr: &Expr) -> Expr {
        let Expr { kind, span } = expr;
        Expr {
            kind: deep(|| self.expr_kind(kind)),
            span: self.span(*span),
        }
    }

    fn boxed(&mut self, expr: &Expr) -> Box<Expr> {
        Box::new(self.expr(expr))
    }

    fn exprs(&mut self, exprs: &[Expr]) -> Vec<Expr> {
        exprs.iter().map(|expr| self.expr(expr)).collect()
    }

    fn expr_kind(&mut self, kind: &ExprKind) -> ExprKind {
        match kind {
            ExprKind::Lit(value) => ExprKind::Lit(self.lit(value)),
            ExprKind::Name(name) => ExprKind::Name(self.ident(name)),
            ExprKind::Constant(name) => ExprKind::Constant(self.ident(name)),
            ExprKind::Unary { op, operand } => ExprKind::Unary {
                op: *op,
                operand: self.boxed(operand),
            },
            ExprKind::Binary { op, left, right } => ExprKind::Binary {
                op: *op,
                left: self.boxed(left),
                right: self.boxed(right),
            },
            ExprKind::Field { base, name } => ExprKind::Field {
                base: self.boxed(base),
                name: self.ident(name),
            },
            ExprKind::Index { base, index } => ExprKind::Index {
                base: self.boxed(base),
                index: self.boxed(index),
            },
            ExprKind::Try(base) => ExprKind::Try(self.boxed(base)),
            ExprKind::Call { callee, args } => ExprKind::Call {
                callee: self.ident(callee),
                args: args.iter().map(|arg| self.arg(arg)).collect(),
            },
            ExprKind::Record { name, fields } => ExprKind::Record {
                name: self.ident(name),
                fields: fields
                    .iter()
                    .map(|(field, value)| (self.ident(field), self.expr(value)))
                    .collect(),
            },
            ExprKind::None => ExprKind::None,
            ExprKind::Wrapped { wrapper, value } => ExprKind::Wrapped {
                wrapper: *wrapper,
                value: self.boxed(value),
            },
            ExprKind::Variant {
                choice,
                option,
                args,
            } => ExprKind::Variant {
                choice: self.ident(choice),
                option: self.ident(option),
                args: self.exprs(args),
            },
            ExprKind::List(items) => ExprKind::List(self.exprs(items)),
        }
    }

    fn arg(&mut self, arg: &Arg) -> Arg {
        let Arg { mode, value, span } = arg;
        Arg {
            mode: *mode,
            value: self.expr(value),
            span: self.span(*span),
        }
    }

    fn lit(&mut self, value: &Lit) -> Lit {
        match value {
            Lit::Int(number) => Lit::Int(*number),
            Lit::Float(number) => {
                self.float_bits.push(number.to_bits());
                Lit::Float(*number)
            }
            Lit::Bool(truth) => Lit::Bool(*truth),
            Lit::Str(text) => Lit::Str(text.clone()),
            Lit::Unit => Lit::Unit,
        }
    }

    fn ident(&mut self, name: &Ident) -> Ident {
        let Ident { text, span } = name;
        Ident {
            text: text.clone(),
            span: self.span(*span),
        }
    }

    fn struct_def(&mut self, record: &StructDef) -> StructDef {
        let StructDef { name, fields, span } = record;
        StructDef {
            name: self.ident(name),
            fields: fields
                .iter()
                .map(|(field, ty)| (self.ident(field), self.type_expr(ty)))
                .collect(),
            span: self.span(*span),
        }
    }

    fn enum_def(&mut self, choice: &EnumDef) -> EnumDef {
        let EnumDef {
            name,
            variants,
            span,
        } = choice;
        EnumDef {
            name: self.ident(name),
            variants: variants
                .iter()
                .map(|variant| self.variant_def(variant))
                .collect(),
            span: self.span(*span),
        }
    }

    fn type_expr(&mut self, ty: &TypeExpr) -> TypeExpr {
        let TypeExpr { name, args, span } = ty;
        TypeExpr {
            name: self.ident(name),
            args: args.iter().map(|ty| self.type_expr(ty)).collect(),
            span: self.span(*span),
        }
    }

    fn variant_def(&mut self, variant: &VariantDef) -> VariantDef {
        let VariantDef {
            name,
            payload,
            span,
        } = variant;
        VariantDef {
            name: self.ident(name),
            payload: payload.iter().map(|ty| self.type_expr(ty)).collect(),
            span: self.span(*span),
        }
    }

    fn param(&mut self, param: &Param) -> Param {
        let Param {
            mode,
            name,
            ty,
            span,
        } = param;
        Param {
            mode: *mode,
            name: self.ident(name),
            ty: self.type_expr(ty),
            span: self.span(*span),
        }
    }
}
