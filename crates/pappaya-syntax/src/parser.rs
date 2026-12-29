use crate::ast::*;
use crate::lexer::{Tok, Token, tokens};
use crate::nesting::{check_nesting, deep};
use pappaya_diag::{Code, Diagnostic, Edit, Fix, Span, diag};

type Parsed<T> = Result<T, Diagnostic>;

pub fn parse(src: &str) -> Parsed<Program> {
    let (tokens, lexical_error) = tokens(src);
    let cut_short_by_the_lexer = lexical_error
        .as_ref()
        .is_some_and(|error| stops_inside_the_lookahead(src, &tokens, error));
    let mut parser = Parser {
        tokens,
        at: 0,
        in_header: false,
        cut_short_by_the_lexer,
        complete_input: lexical_error.is_none(),
    };
    match (parser.items(), lexical_error) {
        (Err(error), Some(lexical)) if starts_before(error.span, lexical.span) => Err(error),
        (_, Some(lexical)) => Err(lexical),
        (parsed, None) => parsed,
    }
}

fn stops_inside_the_lookahead(src: &str, tokens: &[Token], error: &Diagnostic) -> bool {
    match error.code {
        Code::CommentNotAllowed => true,
        Code::UnknownCharacter => tokens
            .len()
            .checked_sub(2)
            .is_none_or(|last| only_layout_between(src, tokens[last].span, error.span)),
        _ => false,
    }
}

fn only_layout_between(src: &str, before: Span, after: Span) -> bool {
    let (mut line, mut col) = (1, 1);
    for c in src.chars() {
        let here = (line, col);
        if here >= (after.line, after.col) {
            break;
        }
        if here >= (before.end_line, before.end_col) && !matches!(c, ' ' | '\t' | '\r' | '\n') {
            return false;
        }
        if c == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    true
}

fn starts_before(first: Span, second: Span) -> bool {
    (first.line, first.col) < (second.line, second.col)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    in_header: bool,
    cut_short_by_the_lexer: bool,
    complete_input: bool,
}

fn join(start: Span, end: Span) -> Span {
    Span {
        line: start.line,
        col: start.col,
        end_line: end.end_line,
        end_col: end.end_col,
        origin: 0,
        node: 0,
        sentence: None,
    }
}

fn is_upper(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
}

fn one_name(text: &str) -> Option<String> {
    match tokens(text) {
        (found, None) => match found.as_slice() {
            [
                Token {
                    tok: Tok::Ident(name),
                    ..
                },
                Token { tok: Tok::Eof, .. },
            ] if name == text => Some(name.clone()),
            _ => None,
        },
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameFault {
    Keyword,
    ReservedForEffects,
    StartsUpper,
    NotOneName,
}

fn one_word(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub fn lower_name_fault(text: &str) -> Option<NameFault> {
    let (found, error) = tokens(text);
    if !one_word(text) {
        return Some(NameFault::NotOneName);
    }
    if error.is_some_and(|d| d.code == Code::ReservedForEffects) {
        return Some(NameFault::ReservedForEffects);
    }
    match found.as_slice() {
        [one, Token { tok: Tok::Eof, .. }] if one.tok.is_keyword() => Some(NameFault::Keyword),
        _ => match one_name(text) {
            Some(name) if is_upper(&name) => Some(NameFault::StartsUpper),
            Some(_) => None,
            None => Some(NameFault::NotOneName),
        },
    }
}

pub fn is_lower_name(text: &str) -> bool {
    lower_name_fault(text).is_none()
}

pub fn is_upper_name(text: &str) -> bool {
    one_name(text)
        .is_some_and(|name| is_upper(&name) && name != NONE && Wrapper::named(&name).is_none())
}

pub fn is_option_name(text: &str) -> bool {
    one_name(text).is_some_and(|name| is_upper(&name))
}

impl Parser {
    fn items(&mut self) -> Parsed<Program> {
        let mut items = Vec::new();
        while !self.check(&Tok::Eof) {
            let item = self.item()?;
            check_nesting(&item)?;
            items.push(item);
        }
        Ok(Program { items })
    }

    fn with_header<T>(
        &mut self,
        in_header: bool,
        parse: impl FnOnce(&mut Self) -> Parsed<T>,
    ) -> Parsed<T> {
        let outer = std::mem::replace(&mut self.in_header, in_header);
        let parsed = parse(self);
        self.in_header = outer;
        parsed
    }

    fn header(&mut self) -> Parsed<Expr> {
        self.with_header(true, Self::expr)
    }

    fn enclosed(&mut self) -> Parsed<Expr> {
        self.with_header(false, Self::expr)
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.at.min(self.tokens.len() - 1)]
    }

    fn peek_at(&self, ahead: usize) -> &Tok {
        &self.tokens[(self.at + ahead).min(self.tokens.len() - 1)].tok
    }

    fn check(&self, tok: &Tok) -> bool {
        &self.peek().tok == tok
    }

    fn advance(&mut self) -> Token {
        let token = self.peek().clone();
        if self.at < self.tokens.len() - 1 {
            self.at += 1;
        }
        token
    }

    fn previous_span(&self) -> Span {
        self.tokens[self.at.saturating_sub(1)].span
    }

    fn unexpected(&self, wanted: &str) -> Diagnostic {
        let found = self.peek();
        diag(
            Code::UnexpectedToken,
            found.span,
            format!("expected {wanted}, found {}", found.tok.describe()),
        )
    }

    fn expect(&mut self, tok: Tok) -> Parsed<Span> {
        if self.check(&tok) {
            Ok(self.advance().span)
        } else {
            Err(self.unexpected(&tok.describe()))
        }
    }

    fn semicolon(&mut self) -> Parsed<()> {
        if self.eat(&Tok::Semi) {
            return Ok(());
        }
        let boundary = match self.peek().tok {
            Tok::LParen => self.peek().span.line > self.previous_span().end_line,
            Tok::Eof => self.complete_input,
            Tok::Let
            | Tok::Var
            | Tok::Return
            | Tok::If
            | Tok::While
            | Tok::For
            | Tok::Match
            | Tok::Ident(_)
            | Tok::RBrace
            | Tok::Function
            | Tok::Struct
            | Tok::Enum
            | Tok::Int(_)
            | Tok::Float(_)
            | Tok::Str(_)
            | Tok::True
            | Tok::False
            | Tok::Not => true,
            _ => false,
        };
        let mut error = self.unexpected("`;`");
        if boundary {
            let previous = self.previous_span();
            let span = Span {
                line: previous.end_line,
                col: previous.end_col,
                ..previous
            };
            error.span = span;
            error.fix = Some(Fix {
                message: "insert `;`".into(),
                edits: vec![Edit {
                    span,
                    replacement: ";".into(),
                }],
            });
        }
        Err(error)
    }

    fn eat(&mut self, tok: &Tok) -> bool {
        let found = self.check(tok);
        if found {
            self.advance();
        }
        found
    }

    fn name(&mut self, what: &str) -> Parsed<Ident> {
        let token = self.peek().clone();
        match token.tok {
            Tok::Ident(text) => {
                self.advance();
                Ok(Ident {
                    text,
                    span: token.span,
                })
            }
            ref tok if tok.is_keyword() => Err(diag(
                Code::ReservedWord,
                token.span,
                format!(
                    "{} is a reserved word and cannot be used as {what}",
                    tok.describe()
                ),
            )),
            _ => Err(self.unexpected(what)),
        }
    }

    fn upper_name(&mut self, what: &str) -> Parsed<Ident> {
        let ident = self.name(what)?;
        if is_upper(&ident.text) {
            Ok(ident)
        } else {
            Err(diag(
                Code::UnexpectedToken,
                ident.span,
                format!(
                    "{what} must start with an uppercase letter, found `{}`",
                    ident.text
                ),
            ))
        }
    }

    fn lower_name(&mut self, what: &str) -> Parsed<Ident> {
        let ident = self.name(what)?;
        if is_upper(&ident.text) {
            Err(diag(
                Code::UnexpectedToken,
                ident.span,
                format!(
                    "{what} must start with a lowercase letter or `_`, found `{}`",
                    ident.text
                ),
            ))
        } else {
            Ok(ident)
        }
    }

    fn comma_list<T>(
        &mut self,
        close: Tok,
        mut element: impl FnMut(&mut Self) -> Parsed<T>,
    ) -> Parsed<Vec<T>> {
        let mut out = Vec::new();
        while !self.check(&close) {
            out.push(element(self)?);
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(close)?;
        Ok(out)
    }

    fn one_or_more<T>(
        &mut self,
        close: Tok,
        mut element: impl FnMut(&mut Self) -> Parsed<T>,
    ) -> Parsed<Vec<T>> {
        let mut out = vec![element(self)?];
        while self.eat(&Tok::Comma) {
            out.push(element(self)?);
        }
        self.expect(close)?;
        Ok(out)
    }

    fn argument_list<T>(&mut self, element: impl FnMut(&mut Self) -> Parsed<T>) -> Parsed<Vec<T>> {
        if self.eat(&Tok::RParen) {
            return Ok(Vec::new());
        }
        self.one_or_more(Tok::RParen, element)
    }

    fn item(&mut self) -> Parsed<Item> {
        match self.peek().tok {
            Tok::Struct => self.struct_def().map(Item::Struct),
            Tok::Enum => self.enum_def().map(Item::Enum),
            Tok::Function => self.function().map(Item::Function),
            Tok::Let | Tok::Var => self.const_def().map(Item::Const),
            _ => Err(self.unexpected("`struct`, `enum`, `function` or `let`")),
        }
    }

    fn struct_def(&mut self) -> Parsed<StructDef> {
        let start = self.expect(Tok::Struct)?;
        let name = self.upper_name("a record name")?;
        self.expect(Tok::LBrace)?;
        let fields = self.comma_list(Tok::RBrace, |p| {
            let field = p.lower_name("a field name")?;
            p.expect(Tok::Colon)?;
            Ok((field, p.type_expr()?))
        })?;
        Ok(StructDef {
            name,
            fields,
            span: join(start, self.previous_span()),
        })
    }

    fn enum_def(&mut self) -> Parsed<EnumDef> {
        let start = self.expect(Tok::Enum)?;
        let name = self.upper_name("a choice name")?;
        self.expect(Tok::LBrace)?;
        let variants = self.comma_list(Tok::RBrace, |p| {
            let name = p.upper_name("an option name")?;
            let payload = if p.eat(&Tok::LParen) {
                p.nonempty_list(Tok::RParen, Self::type_expr)?
            } else {
                Vec::new()
            };
            Ok(VariantDef {
                span: join(name.span, p.previous_span()),
                name,
                payload,
            })
        })?;
        if variants.is_empty() {
            return Err(diag(
                Code::UnexpectedToken,
                self.previous_span(),
                "a choice needs at least one option",
            ));
        }
        Ok(EnumDef {
            name,
            variants,
            span: join(start, self.previous_span()),
        })
    }

    fn function(&mut self) -> Parsed<FnDef> {
        let start = self.expect(Tok::Function)?;
        let name = self.lower_name("a function name")?;
        self.expect(Tok::LParen)?;
        let params = self.argument_list(|p| {
            let mode_start = p.peek().span;
            let mode = p.mode();
            let name = p.lower_name("a parameter name")?;
            p.expect(Tok::Colon)?;
            let ty = p.type_expr()?;
            Ok(Param {
                mode,
                name,
                ty,
                span: join(mode_start, p.previous_span()),
            })
        })?;
        let ret = if self.eat(&Tok::Arrow) {
            Some(self.type_expr()?)
        } else {
            None
        };
        let body = self.block()?;
        Ok(FnDef {
            name,
            params,
            ret,
            body,
            span: join(start, self.previous_span()),
        })
    }

    fn mode(&mut self) -> Mode {
        if self.eat(&Tok::Inout) {
            Mode::Inout
        } else if self.eat(&Tok::Sink) {
            Mode::Sink
        } else {
            Mode::Read
        }
    }

    fn const_def(&mut self) -> Parsed<ConstDef> {
        let mutable = self.check(&Tok::Var);
        let start = self.advance().span;
        let name = self.upper_name("a constant name")?;
        self.expect(Tok::Assign)?;
        if self.check(&Tok::LParen) {
            return Err(diag(
                Code::UnexpectedToken,
                self.peek().span,
                "a constant's value is a single literal, written without parentheses",
            ));
        }
        let value = self.expr()?;
        self.semicolon()?;
        Ok(ConstDef {
            mutable,
            name,
            value,
            span: join(start, self.previous_span()),
        })
    }

    fn type_expr(&mut self) -> Parsed<TypeExpr> {
        let name = self.upper_name("a type")?;
        let args = if self.eat(&Tok::LBracket) {
            self.one_or_more(Tok::RBracket, Self::type_expr)?
        } else {
            Vec::new()
        };
        Ok(TypeExpr {
            span: join(name.span, self.previous_span()),
            name,
            args,
        })
    }

    fn block(&mut self) -> Parsed<Block> {
        deep(|| self.block_contents())
    }

    fn block_contents(&mut self) -> Parsed<Block> {
        let start = self.expect(Tok::LBrace)?;
        let mut stmts = Vec::new();
        while !self.check(&Tok::RBrace) {
            if self.check(&Tok::Eof) {
                return Err(self.unexpected("`}`"));
            }
            stmts.push(self.stmt()?);
        }
        let end = self.expect(Tok::RBrace)?;
        Ok(Block {
            stmts,
            span: join(start, end),
        })
    }

    fn stmt(&mut self) -> Parsed<Stmt> {
        let start = self.peek().span;
        let kind = match self.peek().tok {
            Tok::Let | Tok::Var => self.local()?,
            Tok::Return => self.return_stmt()?,
            Tok::If => self.if_stmt()?,
            Tok::While => {
                self.advance();
                StmtKind::While {
                    cond: self.header()?,
                    body: self.block()?,
                }
            }
            Tok::For => {
                self.advance();
                let var = self.lower_name("a loop variable")?;
                self.expect(Tok::In)?;
                StmtKind::For {
                    var,
                    iter: self.header()?,
                    body: self.block()?,
                }
            }
            Tok::Match => self.match_stmt()?,
            _ => self.expr_or_assign()?,
        };
        Ok(Stmt {
            kind,
            span: join(start, self.previous_span()),
        })
    }

    fn local(&mut self) -> Parsed<StmtKind> {
        let keyword = self.advance();
        let mutable = keyword.tok == Tok::Var;
        let keyword = keyword.span;
        let name = self.lower_name("a variable name")?;
        let ty = if self.eat(&Tok::Colon) {
            Some(self.type_expr()?)
        } else {
            None
        };
        self.expect(Tok::Assign)?;
        let value = self.expr()?;
        self.semicolon()?;
        Ok(StmtKind::Let {
            keyword,
            mutable,
            name,
            ty,
            value,
        })
    }

    fn return_stmt(&mut self) -> Parsed<StmtKind> {
        self.advance();
        let next_statement = self.peek().span.line > self.previous_span().end_line
            && matches!(
                self.peek().tok,
                Tok::Let | Tok::Var | Tok::Return | Tok::If | Tok::While | Tok::For | Tok::Match
            );
        let value = if next_statement || matches!(self.peek().tok, Tok::Semi | Tok::RBrace) {
            None
        } else {
            Some(self.expr()?)
        };
        self.semicolon()?;
        Ok(StmtKind::Return(value))
    }

    fn if_stmt(&mut self) -> Parsed<StmtKind> {
        self.advance();
        let mut arms = vec![(self.header()?, self.block()?)];
        let mut otherwise = None;
        while self.eat(&Tok::Else) {
            if self.eat(&Tok::If) {
                arms.push((self.header()?, self.block()?));
            } else {
                otherwise = Some(self.block()?);
                break;
            }
        }
        Ok(StmtKind::If { arms, otherwise })
    }

    fn match_stmt(&mut self) -> Parsed<StmtKind> {
        self.advance();
        let scrutinee = self.header()?;
        self.expect(Tok::LBrace)?;
        let mut cases = Vec::new();
        while !self.eat(&Tok::RBrace) {
            let start = self.peek().span;
            let pattern = self.pattern()?;
            self.expect(Tok::FatArrow)?;
            let body = self.block()?;
            cases.push(Case {
                pattern,
                body,
                span: join(start, self.previous_span()),
            });
        }
        Ok(StmtKind::Match { scrutinee, cases })
    }

    fn expr_or_assign(&mut self) -> Parsed<StmtKind> {
        let starts_with_name = matches!(&self.peek().tok, Tok::Ident(text) if !is_upper(text));
        let expr = self.expr()?;
        if self.check(&Tok::Assign) {
            if !starts_with_name || !is_place(&expr) {
                return Err(diag(
                    Code::UnexpectedToken,
                    self.peek().span,
                    "only a variable, a field or a list item can be assigned",
                ));
            }
            self.advance();
            let value = self.expr()?;
            self.semicolon()?;
            return Ok(StmtKind::Assign {
                target: expr,
                value,
            });
        }
        self.semicolon()?;
        Ok(StmtKind::Expr(expr))
    }

    fn pattern(&mut self) -> Parsed<Pattern> {
        let token = self.peek().clone();
        match token.tok {
            Tok::Underscore => {
                self.advance();
                Ok(Pattern::Wildcard(token.span))
            }
            Tok::Int(_) | Tok::Float(_) | Tok::Str(_) | Tok::True | Tok::False => {
                let lit = self.literal()?;
                Ok(Pattern::Literal(lit, token.span))
            }
            Tok::Ident(ref text) if text == NONE => {
                self.advance();
                Ok(Pattern::None(token.span))
            }
            Tok::Ident(ref text) if let Some(wrapper) = Wrapper::named(text) => {
                self.advance();
                self.expect(Tok::LParen)?;
                let bind = self.bind()?;
                self.expect(Tok::RParen)?;
                Ok(Pattern::Wrapped {
                    wrapper,
                    bind,
                    span: token.span,
                })
            }
            Tok::Ident(ref text) if is_upper(text) => {
                let choice = self.upper_name("a choice")?;
                self.expect(Tok::Dot)?;
                let option = self.upper_name("an option")?;
                let binds = if self.eat(&Tok::LParen) {
                    self.nonempty_list(Tok::RParen, Self::bind)?
                } else {
                    Vec::new()
                };
                Ok(Pattern::Variant {
                    choice,
                    option,
                    binds,
                    span: join(token.span, self.previous_span()),
                })
            }
            _ => Err(self.unexpected("a pattern")),
        }
    }

    fn bind(&mut self) -> Parsed<Option<Ident>> {
        if self.eat(&Tok::Underscore) {
            Ok(None)
        } else {
            self.lower_name("a name to bind or `_`").map(Some)
        }
    }

    fn nonempty_list<T>(
        &mut self,
        close: Tok,
        element: impl FnMut(&mut Self) -> Parsed<T>,
    ) -> Parsed<Vec<T>> {
        if self.check(&close) {
            return Err(diag(
                Code::UnexpectedToken,
                self.peek().span,
                "an option without values is written without parentheses",
            ));
        }
        self.one_or_more(close, element)
    }

    fn literal(&mut self) -> Parsed<Lit> {
        let token = self.advance();
        Ok(match token.tok {
            Tok::Int(n) => Lit::Int(n),
            Tok::Float(x) => Lit::Float(x),
            Tok::Str(s) => Lit::Str(s),
            Tok::True => Lit::Bool(true),
            Tok::False => Lit::Bool(false),
            other => {
                return Err(diag(
                    Code::UnexpectedToken,
                    token.span,
                    format!("expected a literal, found {}", other.describe()),
                ));
            }
        })
    }

    fn expr(&mut self) -> Parsed<Expr> {
        deep(|| self.or())
    }

    fn prefixed(
        &mut self,
        prefix: &Tok,
        op: UnOp,
        operand: impl FnOnce(&mut Self) -> Parsed<Expr>,
    ) -> Parsed<Expr> {
        let mut starts = Vec::new();
        while self.check(prefix) {
            starts.push(self.advance().span);
        }
        let mut expr = operand(self)?;
        while let Some(start) = starts.pop() {
            expr = Expr {
                span: join(start, expr.span),
                kind: ExprKind::Unary {
                    op,
                    operand: Box::new(expr),
                },
            };
        }
        Ok(expr)
    }

    fn binary_level(
        &mut self,
        operators: &[(Tok, BinOp)],
        mut operand: impl FnMut(&mut Self) -> Parsed<Expr>,
    ) -> Parsed<Expr> {
        let mut left = operand(self)?;
        while let Some(op) = operators
            .iter()
            .find(|(tok, _)| self.check(tok))
            .map(|(_, op)| *op)
        {
            self.advance();
            let right = operand(self)?;
            left = Expr {
                span: join(left.span, right.span),
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
            };
        }
        Ok(left)
    }

    fn or(&mut self) -> Parsed<Expr> {
        self.binary_level(&[(Tok::Or, BinOp::Logic(Logic::Or))], Self::and)
    }

    fn and(&mut self) -> Parsed<Expr> {
        self.binary_level(&[(Tok::And, BinOp::Logic(Logic::And))], Self::not)
    }

    fn not(&mut self) -> Parsed<Expr> {
        self.prefixed(&Tok::Not, UnOp::Not, Self::comparison)
    }

    fn comparison(&mut self) -> Parsed<Expr> {
        const COMPARISONS: [(Tok, BinOp); 6] = [
            (Tok::EqEq, BinOp::Equality(Equality::Eq)),
            (Tok::NotEq, BinOp::Equality(Equality::Ne)),
            (Tok::Lt, BinOp::Compare(Compare::Lt)),
            (Tok::Le, BinOp::Compare(Compare::Le)),
            (Tok::Gt, BinOp::Compare(Compare::Gt)),
            (Tok::Ge, BinOp::Compare(Compare::Ge)),
        ];
        let left = self.sum()?;
        let Some(op) = COMPARISONS
            .iter()
            .find(|(tok, _)| self.check(tok))
            .map(|(_, op)| *op)
        else {
            return Ok(left);
        };
        self.advance();
        let right = self.sum()?;
        if COMPARISONS.iter().any(|(tok, _)| self.check(tok)) {
            return Err(diag(
                Code::UnexpectedToken,
                self.peek().span,
                "comparisons do not chain; combine them with `and`",
            ));
        }
        Ok(Expr {
            span: join(left.span, right.span),
            kind: ExprKind::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            },
        })
    }

    fn sum(&mut self) -> Parsed<Expr> {
        self.binary_level(
            &[
                (Tok::Plus, BinOp::Arith(Arith::Add)),
                (Tok::Minus, BinOp::Arith(Arith::Sub)),
            ],
            Self::term,
        )
    }

    fn term(&mut self) -> Parsed<Expr> {
        self.binary_level(
            &[
                (Tok::Star, BinOp::Arith(Arith::Mul)),
                (Tok::Slash, BinOp::Arith(Arith::Div)),
                (Tok::Percent, BinOp::Arith(Arith::Rem)),
            ],
            Self::unary,
        )
    }

    fn unary(&mut self) -> Parsed<Expr> {
        self.prefixed(&Tok::Minus, UnOp::Neg, Self::postfix)
    }

    fn postfix(&mut self) -> Parsed<Expr> {
        let mut expr = self.primary()?;
        loop {
            let start = expr.span;
            let kind = if self.eat(&Tok::Dot) {
                ExprKind::Field {
                    base: Box::new(expr),
                    name: self.lower_name("a field name")?,
                }
            } else if self.eat(&Tok::LBracket) {
                let index = self.enclosed()?;
                self.expect(Tok::RBracket)?;
                ExprKind::Index {
                    base: Box::new(expr),
                    index: Box::new(index),
                }
            } else if self.eat(&Tok::Question) {
                ExprKind::Try(Box::new(expr))
            } else {
                return Ok(expr);
            };
            expr = Expr {
                kind,
                span: join(start, self.previous_span()),
            };
        }
    }

    fn primary(&mut self) -> Parsed<Expr> {
        let token = self.peek().clone();
        let kind = match token.tok {
            Tok::Int(_) | Tok::Float(_) | Tok::Str(_) | Tok::True | Tok::False => {
                ExprKind::Lit(self.literal()?)
            }
            Tok::LBracket => {
                self.advance();
                ExprKind::List(self.comma_list(Tok::RBracket, Self::enclosed)?)
            }
            Tok::LParen => {
                self.advance();
                if self.eat(&Tok::RParen) {
                    return Ok(Expr {
                        kind: ExprKind::Lit(Lit::Unit),
                        span: join(token.span, self.previous_span()),
                    });
                }
                let inner = self.enclosed()?;
                self.expect(Tok::RParen)?;
                return Ok(Expr {
                    kind: inner.kind,
                    span: join(token.span, self.previous_span()),
                });
            }
            Tok::Ident(ref text) if is_upper(text) => self.upper_primary()?,
            Tok::Ident(_) => {
                let name = self.name("a name")?;
                if self.eat(&Tok::LParen) {
                    ExprKind::Call {
                        callee: name,
                        args: self.argument_list(Self::arg)?,
                    }
                } else {
                    ExprKind::Name(name)
                }
            }
            ref tok if tok.is_keyword() => {
                return Err(diag(
                    Code::ReservedWord,
                    token.span,
                    format!("{} is a reserved word, not a value", tok.describe()),
                ));
            }
            _ => return Err(self.unexpected("a value")),
        };
        Ok(Expr {
            kind,
            span: join(token.span, self.previous_span()),
        })
    }

    fn upper_primary(&mut self) -> Parsed<ExprKind> {
        let name = self.upper_name("a name")?;
        if name.text == NONE {
            return Ok(ExprKind::None);
        }
        if let Some(wrapper) = Wrapper::named(&name.text) {
            self.expect(Tok::LParen)?;
            let value = self.enclosed()?;
            self.expect(Tok::RParen)?;
            return Ok(ExprKind::Wrapped {
                wrapper,
                value: Box::new(value),
            });
        }
        if self.check(&Tok::Dot) && matches!(self.peek_at(1), Tok::Ident(t) if is_upper(t)) {
            self.advance();
            let option = self.upper_name("an option")?;
            let args = if self.eat(&Tok::LParen) {
                self.nonempty_list(Tok::RParen, Self::enclosed)?
            } else {
                Vec::new()
            };
            return Ok(ExprKind::Variant {
                choice: name,
                option,
                args,
            });
        }
        if !self.in_header && self.check(&Tok::LBrace) && self.record_literal_follows() {
            self.advance();
            let fields = self.comma_list(Tok::RBrace, |p| {
                let field = p.lower_name("a field name")?;
                p.expect(Tok::Colon)?;
                Ok((field, p.enclosed()?))
            })?;
            return Ok(ExprKind::Record { name, fields });
        }
        if self.check(&Tok::LParen) {
            return Err(diag(
                Code::UnexpectedToken,
                self.peek().span,
                format!(
                    "`{}` starts with an uppercase letter, so it is not a function; build a record with `{} {{ ... }}`",
                    name.text, name.text
                ),
            ));
        }
        Ok(ExprKind::Constant(name))
    }

    fn record_literal_follows(&self) -> bool {
        match self.peek_at(1) {
            Tok::RBrace => true,
            Tok::Eof => self.cut_short_by_the_lexer,
            Tok::Ident(t) => {
                !is_upper(t)
                    && match self.peek_at(2) {
                        Tok::Colon => true,
                        Tok::Eof => self.cut_short_by_the_lexer,
                        _ => false,
                    }
            }
            _ => false,
        }
    }

    fn arg(&mut self) -> Parsed<Arg> {
        let start = self.peek().span;
        let mode = self.mode();
        let value = self.enclosed()?;
        Ok(Arg {
            mode,
            span: join(start, value.span),
            value,
        })
    }
}

fn is_place(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Name(_) => true,
        ExprKind::Field { base, .. } | ExprKind::Index { base, .. } => is_place(base),
        _ => false,
    }
}

pub fn render(program: &Program) -> String {
    let mut out = String::new();
    for item in &program.items {
        match item {
            Item::Struct(s) => {
                let fields: Vec<String> = s
                    .fields
                    .iter()
                    .map(|(n, t)| format!("{}: {}", n.text, render_type(t)))
                    .collect();
                out += &format!("struct {} {{ {} }}\n", s.name.text, fields.join(", "));
            }
            Item::Enum(e) => {
                let options: Vec<String> = e.variants.iter().map(render_variant_def).collect();
                out += &format!("enum {} {{ {} }}\n", e.name.text, options.join(", "));
            }
            Item::Const(c) => {
                out += &format!(
                    "{} {} = {};\n",
                    if c.mutable { "var" } else { "let" },
                    c.name.text,
                    render_constant_value(&c.value)
                );
            }
            Item::Function(f) => {
                let params: Vec<String> = f
                    .params
                    .iter()
                    .map(|p| {
                        format!(
                            "{}{}: {}",
                            mode_prefix(p.mode),
                            p.name.text,
                            render_type(&p.ty)
                        )
                    })
                    .collect();
                let ret = f
                    .ret
                    .as_ref()
                    .map(|t| format!(" -> {}", render_type(t)))
                    .unwrap_or_default();
                out += &format!(
                    "function {}({}){} {}\n",
                    f.name.text,
                    params.join(", "),
                    ret,
                    render_block(&f.body, 0)
                );
            }
        }
    }
    out
}

fn render_variant_def(v: &VariantDef) -> String {
    if v.payload.is_empty() {
        v.name.text.clone()
    } else {
        format!(
            "{}({})",
            v.name.text,
            v.payload
                .iter()
                .map(render_type)
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

pub(crate) fn mode_prefix(mode: Mode) -> String {
    mode.keyword()
        .map(|word| format!("{word} "))
        .unwrap_or_default()
}

pub(crate) fn render_type(t: &TypeExpr) -> String {
    if t.args.is_empty() {
        t.name.text.clone()
    } else {
        format!(
            "{}[{}]",
            t.name.text,
            t.args
                .iter()
                .map(render_type)
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

fn render_block(block: &Block, depth: usize) -> String {
    let inner: String = block
        .stmts
        .iter()
        .map(|s| {
            format!(
                "{}{}\n",
                "    ".repeat(depth + 1),
                render_stmt(s, depth + 1)
            )
        })
        .collect();
    format!("{{\n{inner}{}}}", "    ".repeat(depth))
}

fn render_stmt(stmt: &Stmt, depth: usize) -> String {
    match &stmt.kind {
        StmtKind::Let {
            mutable,
            name,
            ty,
            value,
            ..
        } => {
            let ty = ty
                .as_ref()
                .map(|t| format!(": {}", render_type(t)))
                .unwrap_or_default();
            format!(
                "{} {}{} = {};",
                if *mutable { "var" } else { "let" },
                name.text,
                ty,
                render_expr(value)
            )
        }
        StmtKind::Assign { target, value } => {
            format!("{} = {};", render_expr(target), render_expr(value))
        }
        StmtKind::Return(None) => "return;".into(),
        StmtKind::Return(Some(e)) => format!("return {};", render_expr(e)),
        StmtKind::If { arms, otherwise } => {
            let arms: Vec<String> = arms
                .iter()
                .map(|(c, b)| format!("if {} {}", render_header(c), render_block(b, depth)))
                .collect();
            let tail = otherwise
                .as_ref()
                .map(|b| format!(" else {}", render_block(b, depth)))
                .unwrap_or_default();
            format!("{}{tail}", arms.join(" else "))
        }
        StmtKind::While { cond, body } => {
            format!(
                "while {} {}",
                render_header(cond),
                render_block(body, depth)
            )
        }
        StmtKind::For { var, iter, body } => format!(
            "for {} in {} {}",
            var.text,
            render_header(iter),
            render_block(body, depth)
        ),
        StmtKind::Match { scrutinee, cases } => {
            let pad = "    ".repeat(depth + 1);
            let cases: String = cases
                .iter()
                .map(|c| {
                    format!(
                        "{pad}{} => {}\n",
                        render_pattern(&c.pattern),
                        render_block(&c.body, depth + 1)
                    )
                })
                .collect();
            format!(
                "match {} {{\n{cases}{}}}",
                render_header(scrutinee),
                "    ".repeat(depth)
            )
        }
        StmtKind::Expr(e) => format!("{};", render_expr(e)),
    }
}

fn render_bind(bind: Option<&Ident>) -> &str {
    bind.map_or("_", |name| name.text.as_str())
}

pub(crate) fn render_pattern(pattern: &Pattern) -> String {
    match pattern {
        Pattern::Wildcard(_) => "_".into(),
        Pattern::Literal(lit, _) => render_lit(lit),
        Pattern::None(_) => NONE.into(),
        Pattern::Wrapped { wrapper, bind, .. } => {
            format!("{}({})", wrapper.name(), render_bind(bind.as_ref()))
        }
        Pattern::Variant {
            choice,
            option,
            binds,
            ..
        } => {
            let qualified = format!("{}.{}", choice.text, option.text);
            if binds.is_empty() {
                qualified
            } else {
                let binds: Vec<&str> = binds.iter().map(|b| render_bind(b.as_ref())).collect();
                format!("{qualified}({})", binds.join(", "))
            }
        }
    }
}

pub(crate) fn render_lit(lit: &Lit) -> String {
    match lit {
        Lit::Int(n) => n.to_string(),
        Lit::Float(x) => float_literal(*x),
        Lit::Bool(b) => b.to_string(),
        Lit::Str(s) => quote(s),
        Lit::Unit => "()".to_string(),
    }
}

fn float_literal(value: f64) -> String {
    let digits = value.to_string();
    if digits.contains('.') {
        digits
    } else {
        format!("{digits}.0")
    }
}

fn render_constant_value(expr: &Expr) -> String {
    deep(|| match &expr.kind {
        ExprKind::Unary { op, operand } => render_unary(*op, operand),
        ExprKind::Binary { op, left, right } => {
            render_binary(*op, left, right, render_constant_value)
        }
        _ => render_expr(expr),
    })
}

fn render_unary(op: UnOp, operand: &Expr) -> String {
    format!("{} {}", op.keyword(), render_expr(operand))
}

fn render_binary(op: BinOp, left: &Expr, right: &Expr, render_left: fn(&Expr) -> String) -> String {
    format!(
        "{} {} {}",
        render_left(left),
        op.symbol(),
        render_expr(right)
    )
}

fn render_header(expr: &Expr) -> String {
    let rendered = render_expr(expr);
    if contains_record(expr) {
        format!("({rendered})")
    } else {
        rendered
    }
}

fn contains_record(expr: &Expr) -> bool {
    let mut children = Vec::new();
    crate::nesting::expr_children(expr, &mut children);
    matches!(expr.kind, ExprKind::Record { .. })
        || children
            .into_iter()
            .any(|child| matches!(child, crate::nesting::Node::Expr(e) if contains_record(e)))
}

pub fn quote(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

pub fn render_expr(expr: &Expr) -> String {
    deep(|| render_expr_kind(expr))
}

fn render_expr_kind(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Lit(lit) => render_lit(lit),
        ExprKind::Name(name) | ExprKind::Constant(name) => name.text.clone(),
        ExprKind::Unary { op, operand } => format!("({})", render_unary(*op, operand)),
        ExprKind::Binary { op, left, right } => {
            format!("({})", render_binary(*op, left, right, render_expr))
        }
        ExprKind::Field { base, name } => format!("{}.{}", render_expr(base), name.text),
        ExprKind::Index { base, index } => format!("{}[{}]", render_expr(base), render_expr(index)),
        ExprKind::Try(inner) => format!("{}?", render_expr(inner)),
        ExprKind::Call { callee, args } => {
            let args: Vec<String> = args
                .iter()
                .map(|a| format!("{}{}", mode_prefix(a.mode), render_expr(&a.value)))
                .collect();
            format!("{}({})", callee.text, args.join(", "))
        }
        ExprKind::Record { name, fields } => {
            let fields: Vec<String> = fields
                .iter()
                .map(|(n, e)| format!("{}: {}", n.text, render_expr(e)))
                .collect();
            format!("{} {{ {} }}", name.text, fields.join(", "))
        }
        ExprKind::None => NONE.into(),
        ExprKind::Wrapped { wrapper, value } => {
            format!("{}({})", wrapper.name(), render_expr(value))
        }
        ExprKind::Variant {
            choice,
            option,
            args,
        } => {
            let qualified = format!("{}.{}", choice.text, option.text);
            if args.is_empty() {
                qualified
            } else {
                format!(
                    "{qualified}({})",
                    args.iter().map(render_expr).collect::<Vec<_>>().join(", ")
                )
            }
        }
        ExprKind::List(items) => format!(
            "[{}]",
            items.iter().map(render_expr).collect::<Vec<_>>().join(", ")
        ),
    }
}
