use std::collections::HashMap;

use pappaya_syntax::ast::{
    BinOp, Expr, ExprKind, FnDef, Lit, Pattern, Stmt, StmtKind, UnOp, Wrapper,
};
use pappaya_syntax::deep;

use super::builtins::builtin_type;
use super::defs::{Defs, returns, written_ret};
use super::ty::{BOOL, FLOAT, INT, LIST, OPTION, RESULT, STRING, Ty, Typed, UNIT, first_arg};

pub(super) type Types = HashMap<*const Expr, Typed>;

type Scope<'a> = HashMap<&'a str, Typed>;

pub(super) fn key(expr: &Expr) -> *const Expr {
    std::ptr::from_ref(expr)
}

pub(super) fn infer(defs: &Defs<'_>) -> Types {
    let mut inference = Inference {
        defs,
        types: Types::new(),
        returns: None,
    };
    for constant in &defs.consts {
        inference.ty(&constant.value, &mut vec![Scope::new()], None);
    }
    for f in &defs.fns {
        inference.function(f);
    }
    inference.types
}

struct Inference<'d, 'a> {
    defs: &'d Defs<'a>,
    types: Types,
    returns: Typed,
}

impl<'a> Inference<'_, 'a> {
    fn function(&mut self, f: &'a FnDef) {
        let params = f
            .params
            .iter()
            .map(|p| (p.name.text.as_str(), Some(Ty::written(&p.ty))))
            .collect();
        self.returns = written_ret(f);
        self.block(&f.body.stmts, &mut vec![params]);
    }

    fn block(&mut self, stmts: &'a [Stmt], env: &mut Vec<Scope<'a>>) {
        env.push(Scope::new());
        for stmt in stmts {
            deep(|| self.stmt(stmt, env));
        }
        env.pop();
    }

    fn scoped_block(&mut self, scope: Scope<'a>, stmts: &'a [Stmt], env: &mut Vec<Scope<'a>>) {
        env.push(scope);
        self.block(stmts, env);
        env.pop();
    }

    fn stmt(&mut self, stmt: &'a Stmt, env: &mut Vec<Scope<'a>>) {
        match &stmt.kind {
            StmtKind::Let {
                name, ty, value, ..
            } => {
                let written = ty.as_ref().map(Ty::written);
                let found = self.ty(value, env, written.as_ref());
                if let Some(scope) = env.last_mut() {
                    scope.insert(&name.text, written.or(found));
                }
            }
            StmtKind::Assign { target, value } => {
                let target_ty = self.ty(target, env, None);
                self.ty(value, env, target_ty.as_ref());
            }
            StmtKind::Return(value) => {
                if let Some(value) = value {
                    let expect = self.returns.clone();
                    self.ty(value, env, expect.as_ref());
                }
            }
            StmtKind::Expr(value) => {
                self.ty(value, env, None);
            }
            StmtKind::If { arms, otherwise } => {
                for (cond, body) in arms {
                    self.ty(cond, env, None);
                    self.block(&body.stmts, env);
                }
                if let Some(body) = otherwise {
                    self.block(&body.stmts, env);
                }
            }
            StmtKind::While { cond, body } => {
                self.ty(cond, env, None);
                self.block(&body.stmts, env);
            }
            StmtKind::For { var, iter, body } => {
                let list = self.ty(iter, env, None);
                let scope = Scope::from([(var.text.as_str(), first_arg(list.as_ref()))]);
                self.scoped_block(scope, &body.stmts, env);
            }
            StmtKind::Match { scrutinee, cases } => {
                let matched = self.ty(scrutinee, env, None);
                for case in cases {
                    let scope = self.case_scope(&case.pattern, matched.as_ref());
                    self.scoped_block(scope, &case.body.stmts, env);
                }
            }
        }
    }

    fn case_scope(&self, pattern: &'a Pattern, matched: Option<&Ty>) -> Scope<'a> {
        let mut scope = Scope::new();
        match pattern {
            Pattern::Wrapped {
                wrapper,
                bind: Some(bind),
                ..
            } => {
                let index = usize::from(*wrapper == Wrapper::Err);
                scope.insert(&bind.text, matched.and_then(|ty| ty.arg(index)));
            }
            Pattern::Variant {
                choice,
                option,
                binds,
                ..
            } => {
                let payload = self.defs.payload(&choice.text, &option.text);
                for (bind, ty) in binds.iter().zip(payload) {
                    if let Some(bind) = bind {
                        scope.insert(&bind.text, Some(ty));
                    }
                }
            }
            _ => {}
        }
        scope
    }

    fn lookup(&self, env: &[Scope<'a>], name: &str) -> Typed {
        if let Some(scope) = env.iter().rev().find(|scope| scope.contains_key(name)) {
            return scope.get(name).cloned().flatten();
        }
        let constant = self.defs.constant(name)?;
        self.types.get(&key(&constant.value)).cloned().flatten()
    }

    fn ty(&mut self, expr: &'a Expr, env: &mut Vec<Scope<'a>>, expect: Option<&Ty>) -> Typed {
        let found = deep(|| self.compute(expr, env, expect));
        self.types.insert(key(expr), found.clone());
        found
    }

    fn compute(&mut self, expr: &'a Expr, env: &mut Vec<Scope<'a>>, expect: Option<&Ty>) -> Typed {
        match &expr.kind {
            ExprKind::Lit(lit) => Some(Ty::plain(lit_type(lit))),
            ExprKind::Name(name) | ExprKind::Constant(name) => self.lookup(env, &name.text),
            ExprKind::Field { base, name } => {
                let record = self.ty(base, env, None)?;
                self.defs.field_type(&record.name, &name.text)
            }
            ExprKind::Index { base, index } => {
                let list = self.ty(base, env, None);
                self.ty(index, env, None);
                first_arg(list.as_ref())
            }
            ExprKind::List(items) => {
                let mut item = first_arg(expect);
                for value in items {
                    let found = self.ty(value, env, item.as_ref());
                    item = item.or(found);
                }
                Some(Ty::of(LIST, vec![item]))
            }
            ExprKind::Record { name, fields } => {
                for (field, value) in fields {
                    let field_ty = self.defs.field_type(&name.text, &field.text);
                    self.ty(value, env, field_ty.as_ref());
                }
                Some(Ty::plain(&name.text))
            }
            ExprKind::Variant {
                choice,
                option,
                args,
            } => {
                let payload = self.defs.payload(&choice.text, &option.text);
                for (value, ty) in args.iter().zip(&payload) {
                    self.ty(value, env, Some(ty));
                }
                Some(Ty::plain(&choice.text))
            }
            ExprKind::Wrapped { wrapper, value } => self.wrapped(*wrapper, value, env, expect),
            ExprKind::None => Some(match expect {
                Some(ty) if ty.name == OPTION => ty.clone(),
                _ => Ty::of(OPTION, vec![None]),
            }),
            ExprKind::Binary {
                op: BinOp::Arith(_),
                left,
                right,
            } => {
                let left = self.ty(left, env, expect);
                let right = self.ty(right, env, expect);
                left.or(right).or_else(|| expect.cloned())
            }
            ExprKind::Binary {
                op: BinOp::Equality(_) | BinOp::Compare(_),
                left,
                right,
            } => {
                let left = self.ty(left, env, None);
                self.ty(right, env, left.as_ref());
                Some(Ty::plain(BOOL))
            }
            ExprKind::Binary { left, right, .. } => {
                self.ty(left, env, None);
                self.ty(right, env, None);
                Some(Ty::plain(BOOL))
            }
            ExprKind::Unary {
                op: UnOp::Neg,
                operand,
            } => self.ty(operand, env, None),
            ExprKind::Unary { operand, .. } => {
                self.ty(operand, env, None);
                Some(Ty::plain(BOOL))
            }
            ExprKind::Try(inner) => {
                let tried = self.ty(inner, env, None);
                first_arg(tried.as_ref())
            }
            ExprKind::Call { callee, args } => {
                let values: Vec<&'a Expr> = args.iter().map(|arg| &arg.value).collect();
                self.call(&callee.text, &values, env)
            }
        }
    }

    fn wrapped(
        &mut self,
        wrapper: Wrapper,
        value: &'a Expr,
        env: &mut Vec<Scope<'a>>,
        expect: Option<&Ty>,
    ) -> Typed {
        let index = usize::from(wrapper == Wrapper::Err);
        let inner_expect = expect.and_then(|ty| ty.arg(index));
        let inner = self.ty(value, env, inner_expect.as_ref());
        Some(match (wrapper, expect) {
            (Wrapper::Some, _) => Ty::of(OPTION, vec![inner]),
            (_, Some(ty)) if ty.name == RESULT => ty.clone(),
            (Wrapper::Ok, _) => Ty::of(RESULT, vec![inner, None]),
            (Wrapper::Err, _) => Ty::of(RESULT, vec![None, inner]),
        })
    }

    fn call(&mut self, callee: &str, args: &[&'a Expr], env: &mut Vec<Scope<'a>>) -> Typed {
        if let Some(f) = self.defs.function(callee) {
            for (value, param) in args.iter().zip(&f.params) {
                let expect = Ty::written(&param.ty);
                self.ty(value, env, Some(&expect));
            }
            return Some(returns(f));
        }
        let mut first = None;
        for (index, value) in args.iter().enumerate() {
            let found = self.ty(value, env, None);
            if index == 0 {
                first = found;
            }
        }
        builtin_type(callee, first.as_ref())
    }
}

fn lit_type(lit: &Lit) -> &'static str {
    match lit {
        Lit::Int(_) => INT,
        Lit::Float(_) => FLOAT,
        Lit::Str(_) => STRING,
        Lit::Bool(_) => BOOL,
        Lit::Unit => UNIT,
    }
}
