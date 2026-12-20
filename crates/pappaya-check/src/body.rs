use pappaya_diag::{Code, Diagnostic, Span, diag};
use pappaya_syntax::ast::{Block, Expr, FnDef, Ident, Stmt, StmtKind};
use pappaya_syntax::deep;

use std::collections::HashSet;

use crate::env::{Binding, FnSig, Globals, Locals};
use crate::expected::Expected;
use crate::rejected::{Lowered, Rejected, already_rejected, both, reject};
use crate::resolved;
use crate::returns::always_returns;
use crate::types::Ty;

fn merge(first: &[Option<Span>], second: &[Option<Span>]) -> Vec<Option<Span>> {
    first
        .iter()
        .zip(second)
        .map(|(first, second)| first.or(*second))
        .collect()
}

pub(crate) struct Checker<'g> {
    pub(crate) globals: &'g Globals<'g>,
    pub(crate) locals: Locals,
    pub(crate) ret: Ty,
    pub(crate) diagnostics: Vec<Diagnostic>,
    earlier: Option<Rejected>,
    unwanted_reads: usize,
}

pub(crate) fn check_function(
    globals: &Globals,
    function: &FnDef,
    signature: &FnSig,
    diagnostics: &mut Vec<Diagnostic>,
) -> Lowered<resolved::Function> {
    let mut checker = Checker {
        globals,
        locals: Locals::default(),
        ret: signature.ret.clone(),
        diagnostics: Vec::new(),
        earlier: already_rejected(diagnostics),
        unwanted_reads: 0,
    };
    let mut named = HashSet::new();
    let first_of_each_name = function
        .params
        .iter()
        .zip(&signature.params)
        .filter(|(param, _)| named.insert(param.name.text.as_str()));
    for (param, (mode, ty)) in first_of_each_name {
        checker
            .locals
            .add(&param.name, ty.clone(), Binding::Param(*mode));
    }
    let body = checker.block(&function.body);
    if checker.ret != Ty::Unit && !always_returns(&function.body) {
        let ret = &checker.ret;
        checker.error(
            Code::MissingReturn,
            function.name.span,
            format!(
                "`{}` may reach its end without returning a {ret}",
                function.name.text
            ),
        );
    }
    let locals = checker.locals.slots();
    let variables = checker.locals.variables().to_vec();
    diagnostics.append(&mut checker.diagnostics);
    Ok(resolved::Function {
        name: function.name.text.clone(),
        span: function.name.span,
        params: function.params.len(),
        modes: signature.params.iter().map(|(mode, _)| *mode).collect(),
        ret: signature.ret.clone(),
        locals,
        variables,
        body: body?,
    })
}

impl Checker<'_> {
    pub(crate) fn error(&mut self, code: Code, span: Span, message: impl Into<String>) -> Rejected {
        reject(&mut self.diagnostics, diag(code, span, message))
    }

    pub(crate) fn unresolved(
        &mut self,
        ty: &Ty,
        span: Span,
        what: &str,
        example: Option<&str>,
    ) -> Rejected {
        if (self.reading_unwanted() || !ty.has_holes())
            && let Some(rejected) = self.rejected_before()
        {
            return rejected;
        }
        let advice = match example {
            Some(example) => format!("write the type, as in `let x: {example} = ...;`"),
            None => "write its type".to_string(),
        };
        self.error(
            Code::CannotInfer,
            span,
            format!("cannot infer the type of {what}; {advice}"),
        )
    }

    pub(crate) fn while_unwanted<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        self.unwanted_reads += 1;
        let result = read(self);
        self.unwanted_reads -= 1;
        result
    }

    pub(crate) fn explaining_inference<T>(&mut self, check: impl FnOnce(&mut Self) -> T) -> T {
        let start = self.diagnostics.len();
        let checked = check(self);
        let explained = self.diagnostics[start..]
            .iter()
            .any(|found| found.code != Code::CannotInfer);
        if explained {
            let inside = self.diagnostics.split_off(start);
            self.diagnostics.extend(
                inside
                    .into_iter()
                    .filter(|found| found.code != Code::CannotInfer),
            );
        }
        checked
    }

    pub(crate) fn reading_unwanted(&self) -> bool {
        self.unwanted_reads > 0
    }

    pub(crate) fn rejected_before(&self) -> Option<Rejected> {
        self.earlier.or_else(|| already_rejected(&self.diagnostics))
    }

    pub(crate) fn declare(
        &mut self,
        name: &Ident,
        ty: Ty,
        binding: Binding,
    ) -> Lowered<resolved::LocalId> {
        self.locals.declare(name, ty, binding).map_err(|_| {
            self.error(
                Code::DuplicateDefinition,
                name.span,
                format!("`{}` is already defined in this function", name.text),
            )
        })
    }

    pub(crate) fn block(&mut self, block: &Block) -> Lowered<resolved::Block> {
        deep(|| self.block_statements(block))
    }

    fn block_statements(&mut self, block: &Block) -> Lowered<resolved::Block> {
        self.locals.push_scope();
        let first_slot = self.locals.next_slot();
        let statements: Vec<Lowered<resolved::Stmt>> = block
            .stmts
            .iter()
            .map(|statement| self.statement(statement))
            .collect();
        let locals = first_slot..self.locals.next_slot();
        self.locals.pop_scope();
        let statements: Lowered<Vec<resolved::Stmt>> = statements.into_iter().collect();
        statements.map(|statements| resolved::Block { statements, locals })
    }

    fn statement(&mut self, statement: &Stmt) -> Lowered<resolved::Stmt> {
        match &statement.kind {
            StmtKind::Let {
                keyword,
                mutable,
                name,
                ty,
                value,
            } => {
                let globals = self.globals;
                let declared = ty
                    .as_ref()
                    .map(|written| globals.resolve(written, &mut self.diagnostics));
                let found = self.check_expr(value, Expected::from(declared.as_ref()));
                let binding = if *mutable {
                    Binding::Var
                } else {
                    Binding::Let { keyword: *keyword }
                };
                let local = self.declare(name, declared.unwrap_or(found.ty), binding);
                let (local, value) = both(local, found.expr)?;
                Ok(resolved::Stmt::Let { local, value })
            }
            StmtKind::Assign { target, value } => self.assignment(target, value),
            StmtKind::Return(value) => self.return_statement(value.as_ref(), statement.span),
            StmtKind::If { arms, otherwise } => self.if_statement(arms, otherwise.as_ref()),
            StmtKind::While { cond, body } => {
                let before = self.locals.sink_state();
                let condition = self.condition(cond);
                let after_condition = self.locals.sink_state();
                let lowered_body = self.block(body);
                self.end_of_loop_body(&before, body);
                let after_loop = merge(&after_condition, &self.locals.sink_state());
                self.locals.restore_sink_state(&after_loop);
                let (condition, body) = both(condition, lowered_body)?;
                Ok(resolved::Stmt::While { condition, body })
            }
            StmtKind::For { var, iter, body } => self.for_statement(var, iter, body),
            StmtKind::Match { scrutinee, cases } => {
                self.check_match(scrutinee, cases, statement.span)
            }
            StmtKind::Expr(expr) => Ok(resolved::Stmt::Expr(
                self.infer(expr, Expected::Deferred).expr?,
            )),
        }
    }

    fn for_statement(&mut self, var: &Ident, iter: &Expr, body: &Block) -> Lowered<resolved::Stmt> {
        let list = self.infer(iter, Expected::Free);
        let item_ty = match list.ty {
            Ty::List(item) => *item,
            Ty::Unknown => Ty::Unknown,
            other => {
                self.error(
                    Code::ForNeedsList,
                    iter.span,
                    format!("`for` needs a List, found {other}"),
                );
                Ty::Unknown
            }
        };
        let before = self.locals.sink_state();
        self.locals.push_scope();
        let item = self.declare(var, item_ty, Binding::LoopItem);
        let lowered_body = self.block(body);
        self.locals.pop_scope();
        self.end_of_loop_body(&before, body);
        let after_loop = merge(&before, &self.locals.sink_state());
        self.locals.restore_sink_state(&after_loop);
        let ((item, list), body) = both(both(item, list.expr), lowered_body)?;
        Ok(resolved::Stmt::For { item, list, body })
    }

    fn if_statement(
        &mut self,
        arms: &[(Expr, Block)],
        otherwise: Option<&Block>,
    ) -> Lowered<resolved::Stmt> {
        let mut exits = Vec::new();
        let mut lowered_arms = Vec::new();
        for (condition, body) in arms {
            let condition = self.condition(condition);
            let before_body = self.locals.sink_state();
            let lowered_body = self.block(body);
            if !always_returns(body) {
                exits.push(self.locals.sink_state());
            }
            self.locals.restore_sink_state(&before_body);
            lowered_arms.push(both(condition, lowered_body));
        }
        let otherwise_at = otherwise.map(|block| block.span);
        let lowered_otherwise = match otherwise {
            Some(body) => {
                let lowered = self.block(body);
                if !always_returns(body) {
                    exits.push(self.locals.sink_state());
                }
                lowered
            }
            None => {
                exits.push(self.locals.sink_state());
                Ok(resolved::Block::default())
            }
        };
        self.join_exits(exits);
        let arms: Lowered<Vec<(resolved::Expr, resolved::Block)>> =
            lowered_arms.into_iter().collect();
        let (arms, otherwise) = both(arms, lowered_otherwise)?;
        Ok(resolved::Stmt::If {
            arms,
            otherwise,
            otherwise_at,
        })
    }

    pub(crate) fn branches<T>(
        &mut self,
        branches: Vec<T>,
        mut check_branch: impl FnMut(&mut Self, T) -> bool,
    ) {
        let before = self.locals.sink_state();
        let mut exits = Vec::new();
        for branch in branches {
            self.locals.restore_sink_state(&before);
            if check_branch(self, branch) {
                exits.push(self.locals.sink_state());
            }
        }
        self.locals.restore_sink_state(&before);
        self.join_exits(exits);
    }

    fn join_exits(&mut self, exits: Vec<Vec<Option<Span>>>) {
        if let Some(joined) = exits
            .into_iter()
            .reduce(|joined, exit| merge(&joined, &exit))
        {
            self.locals.restore_sink_state(&joined);
        }
    }

    fn end_of_loop_body(&mut self, before: &[Option<Span>], body: &Block) {
        if always_returns(body) {
            return;
        }
        let after = self.locals.sink_state();
        for (was, is) in before.iter().zip(&after) {
            if let (None, Some(span)) = (was, is) {
                self.error(
                    Code::UseAfterSink,
                    *span,
                    "this value is given away with `sink` inside a loop and not assigned again before the loop body ends",
                );
            }
        }
    }

    fn condition(&mut self, condition: &Expr) -> Lowered<resolved::Expr> {
        let found = self.infer(condition, Expected::of(&Ty::Bool));
        if !found.ty.fits(&Ty::Bool) {
            self.error(
                Code::ConditionNotBool,
                condition.span,
                format!("a condition must be a Bool, found {}", found.ty),
            );
        }
        found.expr
    }

    fn return_statement(&mut self, value: Option<&Expr>, span: Span) -> Lowered<resolved::Stmt> {
        let value = match (value, self.ret.clone()) {
            (None, Ty::Unit) => None,
            (None, wanted) => {
                return Err(self.error(
                    Code::TypeMismatch,
                    span,
                    format!("this function returns {wanted}, so `return` needs a value"),
                ));
            }
            (Some(value), Ty::Unit) => {
                let refused = self.error(
                    Code::TypeMismatch,
                    value.span,
                    "this function has no result type, so `return` takes no value",
                );
                self.infer_unwanted(value);
                return Err(refused);
            }
            (Some(value), wanted) => Some(self.check_expr(value, Expected::of(&wanted)).expr?),
        };
        Ok(resolved::Stmt::Return { value, span })
    }
}
