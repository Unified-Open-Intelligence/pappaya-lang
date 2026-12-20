use pappaya_diag::Span;
use pappaya_syntax::ast::{
    Arith, BinOp, Block, Case, Expr, ExprKind, Lit, Pattern, Stmt, StmtKind, TypeExpr, Wrapper,
};
use pappaya_syntax::deep;

use super::builtins::{is_builtin, is_handle, is_handle_type, is_phrase_builtin};
use super::runs::local;
use super::sentences::{Role, Sent};
use super::speaker::Speaker;
use super::tree::{call_of, is_unit_lit, mentions, positions_simple, root_name, same, tried_call};
use super::ty::{FLOAT, INT, STDERR, STDOUT, Ty};
use super::words::{join, upper_first};

impl<'a> Speaker<'a> {
    pub(super) fn block(&mut self, stmts: &'a [Stmt]) -> Vec<Sent> {
        self.placed_block(stmts)
            .into_iter()
            .flat_map(|(_, said)| said)
            .collect()
    }

    pub(super) fn placed_block(&mut self, stmts: &'a [Stmt]) -> Vec<(Span, Vec<Sent>)> {
        let mut out = Vec::new();
        let mut at = 0;
        while at < stmts.len() {
            let span = stmts[at].span;
            if let Some((sent, used)) = self.run_at(stmts, at) {
                out.push((span, vec![sent]));
                at += used;
                continue;
            }
            out.push((span, deep(|| self.stmt(&stmts[at]))));
            at += 1;
        }
        out
    }

    pub(super) fn ask(&self, stmts: &'a [Stmt], at: usize) -> Option<Sent> {
        let helper = self.an.helper?;
        let StmtKind::Expr(printed) = &stmts[at].kind else {
            return None;
        };
        let (callee, args) = call_of(printed)?;
        let ("print", [handle, question]) = (callee, args.as_slice()) else {
            return None;
        };
        let asks =
            matches!(question.kind, ExprKind::Lit(Lit::Str(_))) && self.has_type(handle, STDOUT);
        let read = local(stmts.get(at + 1)?)
            .filter(|read| !read.mutable && read.ty.is_none())
            .filter(|read| tried_call(read.value).is_some_and(|(_, callee, _)| callee == helper))?;
        asks.then(|| {
            Sent::plain(format!(
                "Ask {} and call the answer {}",
                self.whole(question),
                self.local(&read.name.text)
            ))
        })
    }

    fn stmt(&mut self, stmt: &'a Stmt) -> Vec<Sent> {
        match &stmt.kind {
            StmtKind::Let {
                mutable,
                name,
                ty,
                value,
                ..
            } => vec![self.let_stmt(*mutable, &name.text, ty.as_ref(), value)],
            StmtKind::Assign { target, value } => vec![self.assign(target, value)],
            StmtKind::Expr(value) => vec![self.expr_stmt(value)],
            StmtKind::Return(value) => vec![self.give_back(value.as_ref())],
            StmtKind::If { arms, otherwise } => self.if_stmt(arms, otherwise.as_ref()),
            StmtKind::While { cond, body } => {
                let head = format!("While {}", self.cond(cond));
                vec![Sent::owning(head, Role::Owner, self.steps(&body.stmts))]
            }
            StmtKind::For { var, iter, body } => {
                self.items.insert(&var.text);
                let head = format!(
                    "For each {} in {}",
                    self.an.say_value_name(&var.text),
                    self.whole(iter)
                );
                vec![Sent::owning(head, Role::Owner, self.steps(&body.stmts))]
            }
            StmtKind::Match { scrutinee, cases } => {
                let cases = cases.iter().map(|case| self.case(case)).collect();
                let head = format!("Depending on {}", self.whole(scrutinee));
                vec![Sent::owning(head, Role::Depending, cases)]
            }
        }
    }

    fn let_stmt(&self, mutable: bool, name: &str, ty: Option<&TypeExpr>, value: &Expr) -> Sent {
        let said = self.local(name);
        if !mutable
            && ty.is_none()
            && let Some(read) = self.read_sentence(value, &said)
        {
            return read;
        }
        let kind = ty
            .map(|ty| format!(" ({})", self.an.kind(&Ty::written(ty))))
            .unwrap_or_default();
        if mutable {
            Sent::plain(format!("Start {said}{kind} at {}", self.whole(value)))
        } else {
            Sent::plain(format!("Let {said}{kind} be {}", self.whole(value)))
        }
    }

    fn read_sentence(&self, value: &Expr, said: &str) -> Option<Sent> {
        let (_, callee, args) = tried_call(value)?;
        let head = match (callee, args.as_slice()) {
            (helper, _) if self.an.is_helper(helper) => {
                format!("Read a line and call it {said}")
            }
            ("read_all", _) => format!("Read the rest of the input and call it {said}"),
            ("read_file", [_, path, ..]) => {
                format!("Read the file {} and call it {said}", self.slot(path))
            }
            _ => return None,
        };
        Some(Sent::plain(head))
    }

    fn assign(&self, target: &Expr, value: &Expr) -> Sent {
        let numeric = self.has_type(target, INT) || self.has_type(target, FLOAT);
        if numeric
            && positions_simple(target)
            && let ExprKind::Binary {
                op: BinOp::Arith(Arith::Add),
                left,
                right,
            } = &value.kind
            && same(left, target)
        {
            return Sent::plain(format!(
                "Add {} to {}",
                self.whole(right),
                self.whole(target)
            ));
        }
        Sent::plain(format!(
            "Set {} to {}",
            self.whole(target),
            self.whole(value)
        ))
    }

    fn expr_stmt(&self, expr: &Expr) -> Sent {
        if let Some((callee, args)) = call_of(expr) {
            match (callee, args.as_slice()) {
                ("push", [place, value, ..])
                    if positions_simple(place) && !mentions(value, root_name(place)) =>
                {
                    return Sent::plain(format!(
                        "Add {} to {}",
                        self.whole(value),
                        self.whole(place)
                    ));
                }
                ("print" | "write", [handle, value]) => {
                    return Sent::plain(self.say_sentence(callee, handle, value));
                }
                _ => {}
            }
            if self.callable(callee) {
                let text = self.call_text(callee, &args);
                return if self.gives_result(callee) {
                    Sent::plain(format!("Work out the outcome of {text}"))
                } else {
                    Sent::plain(upper_first(&text))
                };
            }
        }
        if let Some((_, callee, args)) = tried_call(expr)
            && let ("write_file", [_, path, value, ..]) = (callee, args.as_slice())
        {
            return Sent::plain(format!(
                "Write {} to the file {}",
                self.slot(value),
                self.slot(path)
            ));
        }
        if let Some((_, callee, args)) = tried_call(expr)
            && let ("rename_file", [_, from, to]) = (callee, args.as_slice())
            && self.an.defs.function(callee).is_none()
        {
            return Sent::plain(format!(
                "Rename the file {} to {}",
                self.slot(from),
                self.slot(to)
            ));
        }
        Sent::plain(format!("Work out {}", self.whole(expr)))
    }

    fn give_back(&self, value: Option<&Expr>) -> Sent {
        let Some(value) = value else {
            return Sent::plain("Stop");
        };
        let ret = self.current_ret();
        let gives_result = ret.as_ref().is_some_and(|ret| ret.is_result());
        let ok_is_unit = ret.as_ref().is_some_and(|ret| ret.ok_is_unit());
        let head = match &value.kind {
            ExprKind::Wrapped {
                wrapper: Wrapper::Ok,
                value: inner,
            } if ok_is_unit && is_unit_lit(inner) => "Stop".to_string(),
            ExprKind::Wrapped {
                wrapper: Wrapper::Err,
                value: inner,
            } if gives_result => format!("Give back failure with {}", self.slot(inner)),
            ExprKind::Wrapped {
                wrapper: Wrapper::Ok,
                value: inner,
            } if gives_result => match &inner.kind {
                _ if holds_failure(inner) => format!("Give back {}", self.whole(value)),
                _ if !is_unit_lit(inner) => format!("Give back {}", self.whole(inner)),
                _ => format!("Give back {}", self.whole(value)),
            },
            _ => format!("Give back {}", self.whole(value)),
        };
        Sent::plain(head)
    }

    fn if_stmt(&mut self, arms: &'a [(Expr, Block)], otherwise: Option<&'a Block>) -> Vec<Sent> {
        let mut out = Vec::new();
        for (index, (cond, body)) in arms.iter().enumerate() {
            let (head, role) = if index == 0 {
                (format!("If {}", self.cond(cond)), Role::Owner)
            } else {
                (
                    format!("Otherwise, if {}", self.cond(cond)),
                    Role::Otherwise,
                )
            };
            out.push(Sent::owning(head, role, self.steps(&body.stmts)));
        }
        if let Some(body) = otherwise {
            out.push(Sent::owning(
                "Otherwise",
                Role::Otherwise,
                self.steps(&body.stmts),
            ));
        }
        out
    }

    fn case(&mut self, case: &'a Case) -> Sent {
        let head = match &case.pattern {
            Pattern::Wildcard(_) => "Otherwise".to_string(),
            pattern => format!("If it is {}", self.pattern(pattern)),
        };
        Sent::owning(head, Role::Owner, self.steps(&case.body.stmts))
    }

    fn pattern(&mut self, pattern: &'a Pattern) -> String {
        match pattern {
            Pattern::Wildcard(_) => "anything".to_string(),
            Pattern::Literal(lit, _) => self.lit_text(lit),
            Pattern::None(_) => "no value".to_string(),
            Pattern::Wrapped { wrapper, bind, .. } => {
                let word = match wrapper {
                    Wrapper::Some => "some",
                    Wrapper::Ok => "success with",
                    Wrapper::Err => "failure with",
                };
                format!(
                    "{word} {}",
                    self.bind(bind.as_ref().map(|b| b.text.as_str()))
                )
            }
            Pattern::Variant {
                choice,
                option,
                binds,
                ..
            } => {
                let said = self.an.say_option(&choice.text, &option.text);
                if binds.is_empty() {
                    return said;
                }
                let binds: Vec<String> = binds
                    .iter()
                    .map(|bind| self.bind(bind.as_ref().map(|b| b.text.as_str())))
                    .collect();
                format!("{said} with {}", join(&binds, "and"))
            }
        }
    }

    fn bind(&mut self, bind: Option<&'a str>) -> String {
        match bind {
            Some(name) => {
                self.bound.insert(name);
                self.an.say_value_name(name)
            }
            None => "anything".to_string(),
        }
    }

    pub(super) fn say_sentence(&self, callee: &str, handle: &Expr, value: &Expr) -> String {
        let text = match call_of(value) {
            Some(("to_string", args)) if args.len() == 1 && self.has_type(args[0], INT) => {
                self.whole(args[0])
            }
            _ => self.whole(value),
        };
        format!("Say {text}{}", self.say_additions(callee, handle))
    }

    pub(super) fn say_additions(&self, callee: &str, handle: &Expr) -> String {
        let mut extra = String::new();
        if self.has_type(handle, STDERR) {
            extra += " on standard error";
        }
        if callee == "write" {
            extra += " without a line end";
        }
        extra
    }

    pub(super) fn callable(&self, name: &str) -> bool {
        if self.an.is_adjective(name) {
            return false;
        }
        self.an.defs.function(name).is_some() || (is_builtin(name) && !is_phrase_builtin(name))
    }

    pub(super) fn gives_result(&self, name: &str) -> bool {
        self.an.defs.ret_of(name).is_some_and(|ret| ret.is_result())
    }

    pub(super) fn call_text(&self, callee: &str, args: &[&Expr]) -> String {
        let shown: Vec<&Expr> = match self.an.defs.function(callee) {
            Some(f) => args
                .iter()
                .zip(&f.params)
                .filter(|(_, p)| !is_handle(&p.ty.name.text))
                .map(|(arg, _)| *arg)
                .collect(),
            None => args
                .iter()
                .copied()
                .filter(|arg| !is_handle_type(self.an.type_of(arg)))
                .collect(),
        };
        let name = self.an.say_proc(callee);
        if shown.is_empty() {
            return name;
        }
        let slots: Vec<String> = shown.iter().map(|arg| self.slot(arg)).collect();
        format!("{name} using {}", join(&slots, "and"))
    }

    pub(super) fn has_type(&self, expr: &Expr, name: &str) -> bool {
        self.an.type_of(expr).is_some_and(|ty| ty.is_plain(name))
    }
}

fn passes_failure_on(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Try(inner)
        | ExprKind::Wrapped {
            wrapper: Wrapper::Ok,
            value: inner,
        } => holds_failure(inner),
        ExprKind::Field { base, .. } | ExprKind::Index { base, .. } => holds_failure(base),
        _ => false,
    }
}

fn holds_failure(expr: &Expr) -> bool {
    is_failure_lit(expr) || passes_failure_on(expr)
}

fn is_failure_lit(expr: &Expr) -> bool {
    matches!(
        expr.kind,
        ExprKind::Wrapped {
            wrapper: Wrapper::Err,
            ..
        }
    )
}
