use std::collections::HashSet;

use pappaya_diag::{Code, Edit, Fix, Span, diag};
use pappaya_syntax::ast::{Arg, Expr, ExprKind, Ident, Marker, Mode};

use crate::body::Checker;
use crate::env::Binding;
use crate::expected::Expected;
use crate::exprs::Typed;
use crate::rejected::{Lowered, already_rejected, both};
use crate::resolved::{self, Place};
use crate::types::Ty;

fn described(mode: Mode) -> String {
    mode.keyword()
        .map_or_else(|| "no marker".to_string(), |word| format!("`{word}`"))
}

fn place_base(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Field { base, .. } | ExprKind::Index { base, .. } => place_base(base),
        _ => expr,
    }
}

pub(crate) fn place_root(expr: &Expr) -> Option<&Ident> {
    match &place_base(expr).kind {
        ExprKind::Name(name) => Some(name),
        _ => None,
    }
}

fn place_indexes(place: &Expr) -> impl Iterator<Item = &Expr> {
    let mut indexes = Vec::new();
    let mut current = place;
    loop {
        match &current.kind {
            ExprKind::Field { base, .. } => current = base,
            ExprKind::Index { base, index } => {
                indexes.push(index.as_ref());
                current = base;
            }
            _ => return indexes.into_iter(),
        }
    }
}

fn mentions(expr: &Expr, name: &str) -> bool {
    match &expr.kind {
        ExprKind::Lit(_) | ExprKind::Constant(_) | ExprKind::None => false,
        ExprKind::Name(ident) => ident.text == name,
        ExprKind::Unary { operand: inner, .. }
        | ExprKind::Field { base: inner, .. }
        | ExprKind::Try(inner)
        | ExprKind::Wrapped { value: inner, .. } => mentions(inner, name),
        ExprKind::Binary { left, right, .. } => mentions(left, name) || mentions(right, name),
        ExprKind::Index { base, index } => mentions(base, name) || mentions(index, name),
        ExprKind::Call { args, .. } => args.iter().any(|arg| mentions(&arg.value, name)),
        ExprKind::Record { fields, .. } => fields.iter().any(|(_, value)| mentions(value, name)),
        ExprKind::Variant { args, .. } | ExprKind::List(args) => {
            args.iter().any(|value| mentions(value, name))
        }
    }
}

fn inout_roots<'a>(expr: &'a Expr, roots: &mut Vec<&'a str>) {
    match &expr.kind {
        ExprKind::Lit(_) | ExprKind::Name(_) | ExprKind::Constant(_) | ExprKind::None => {}
        ExprKind::Unary { operand: inner, .. }
        | ExprKind::Field { base: inner, .. }
        | ExprKind::Try(inner)
        | ExprKind::Wrapped { value: inner, .. } => inout_roots(inner, roots),
        ExprKind::Binary { left, right, .. } => {
            inout_roots(left, roots);
            inout_roots(right, roots);
        }
        ExprKind::Index { base, index } => {
            inout_roots(base, roots);
            inout_roots(index, roots);
        }
        ExprKind::Call { args, .. } => {
            for arg in args {
                if arg.mode == Mode::Inout
                    && let Some(root) = place_root(&arg.value)
                {
                    roots.push(&root.text);
                }
                inout_roots(&arg.value, roots);
            }
        }
        ExprKind::Record { fields, .. } => fields
            .iter()
            .for_each(|(_, value)| inout_roots(value, roots)),
        ExprKind::Variant { args, .. } | ExprKind::List(args) => {
            args.iter().for_each(|value| inout_roots(value, roots))
        }
    }
}

impl Checker<'_> {
    pub(crate) fn check_call_modes(&mut self, modes: &[Mode], args: &[Arg]) -> Lowered<()> {
        let before = self.diagnostics.len();
        for (arg, mode) in args.iter().zip(modes) {
            match (arg.mode, mode.marker()) {
                (Mode::Read, Some(wanted)) => self.missing_marker(arg, wanted),
                (marked, _) if marked != *mode => {
                    self.error(
                        Code::ModeMarkerMismatch,
                        arg.span,
                        format!(
                            "this argument is marked {}, but the parameter takes {}",
                            described(marked),
                            described(*mode)
                        ),
                    );
                }
                _ => {}
            }
            if *mode == Mode::Inout
                && !self.is_mutable_place(&arg.value)
                && !self.names_nothing(&arg.value)
            {
                self.error(
                    Code::InoutNotMutablePlace,
                    arg.value.span,
                    "an `inout` argument must be a mutable place: a `var` local, an `inout` or `sink` parameter, or a field or item of one",
                );
            }
        }
        self.check_exclusive_access(modes, args);
        already_rejected(&self.diagnostics[before..]).map_or(Ok(()), Err)
    }

    fn missing_marker(&mut self, arg: &Arg, wanted: Marker) {
        let word = wanted.keyword();
        let start = Span {
            line: arg.span.line,
            col: arg.span.col,
            end_line: arg.span.line,
            end_col: arg.span.col,
            origin: 0,
            node: 0,
            sentence: arg.span.sentence,
        };
        let mut diagnostic = diag(
            Code::MissingModeMarker,
            arg.span,
            format!("this parameter is `{word}`, so mark the argument `{word}`"),
        );
        if wanted == Marker::Sink || self.is_mutable_place(&arg.value) {
            diagnostic.fix = Some(Fix {
                message: format!("mark the argument `{word}`"),
                edits: vec![Edit {
                    span: start,
                    replacement: format!("{word} "),
                }],
            });
        }
        self.diagnostics.push(diagnostic);
    }

    fn names_nothing(&self, value: &Expr) -> bool {
        match &place_base(value).kind {
            ExprKind::Name(name) => self.locals.lookup(&name.text).is_none(),
            ExprKind::Constant(name) => !self.globals.constants.contains_key(&name.text),
            _ => false,
        }
    }

    fn is_mutable_place(&self, value: &Expr) -> bool {
        place_root(value)
            .and_then(|root| self.locals.lookup(&root.text))
            .is_some_and(|local| local.mutable())
    }

    fn check_exclusive_access(&mut self, modes: &[Mode], args: &[Arg]) {
        let mut reported = HashSet::new();
        for (inout_index, inout_arg) in args
            .iter()
            .enumerate()
            .filter(|(index, _)| modes.get(*index) == Some(&Mode::Inout))
        {
            let Some(root) = place_root(&inout_arg.value) else {
                continue;
            };
            if place_indexes(&inout_arg.value).any(|position| mentions(position, &root.text))
                && reported.insert((inout_index, inout_index))
            {
                self.exclusivity_error(inout_arg, &root.text);
            }
            for (other_index, other) in args.iter().enumerate() {
                let pair = (inout_index.min(other_index), inout_index.max(other_index));
                if other_index == inout_index
                    || !mentions(&other.value, &root.text)
                    || !reported.insert(pair)
                {
                    continue;
                }
                self.exclusivity_error(&args[pair.1], &root.text);
            }
        }
    }

    fn exclusivity_error(&mut self, arg: &Arg, root: &str) {
        self.error(
            Code::ExclusivityViolation,
            arg.span,
            format!(
                "`{root}` is passed `inout`, so it cannot appear anywhere else in the same call"
            ),
        );
    }

    pub(crate) fn argument(
        &mut self,
        mode: Mode,
        value: Lowered<resolved::Expr>,
        span: Span,
    ) -> Lowered<resolved::Arg> {
        match mode {
            Mode::Inout => self.place(value, span).map(resolved::Arg::Inout),
            Mode::Read | Mode::Sink => value.map(resolved::Arg::Value),
        }
    }

    fn place(&mut self, value: Lowered<resolved::Expr>, span: Span) -> Lowered<Place> {
        Place::of(value?)
            .ok_or_else(|| self.unresolved(&Ty::Unknown, span, "this `inout` argument", None))
    }

    fn assigned(&mut self, target: Lowered<resolved::Expr>, span: Span) -> Lowered<Place> {
        Place::of(target?).ok_or_else(|| {
            self.error(
                Code::ImmutableAssignment,
                span,
                "only a variable, a field of one or an item of one can be assigned",
            )
        })
    }

    pub(crate) fn after_argument(&mut self, arg: &Arg, mode: Mode) {
        if mode != Mode::Sink {
            return;
        }
        if let ExprKind::Name(name) = &arg.value.kind
            && let Some(mut local) = self.locals.lookup_mut(&name.text)
        {
            local.sunk_at = Some(arg.span);
        }
    }

    pub(crate) fn assignment(&mut self, target: &Expr, value: &Expr) -> Lowered<resolved::Stmt> {
        let target_found = match &target.kind {
            ExprKind::Name(name) => match self.locals.lookup(&name.text) {
                Some(local) => Typed {
                    ty: local.ty.clone(),
                    expr: Ok(resolved::Expr {
                        kind: resolved::ExprKind::Local(local.slot),
                        span: target.span,
                        ty: local.ty.clone(),
                    }),
                },
                None => self.infer(target, Expected::Deferred),
            },
            _ => self.infer(target, Expected::Deferred),
        };
        let place = self.assigned(target_found.expr, target.span);
        let checked = match place {
            Ok(_) => self.check_expr(value, Expected::of(&target_found.ty)).expr,
            Err(refused) => {
                self.infer_unwanted(value);
                Err(refused)
            }
        };
        self.check_assignment_target(target, value);
        let (target, value) = both(place, checked)?;
        Ok(resolved::Stmt::Assign { target, value })
    }

    fn check_assignment_target(&mut self, target: &Expr, value: &Expr) {
        let Some(root) = place_root(target) else {
            return;
        };
        let mut roots = Vec::new();
        inout_roots(value, &mut roots);
        for position in place_indexes(target) {
            inout_roots(position, &mut roots);
        }
        if roots.contains(&root.text.as_str()) {
            self.error(
                Code::ExclusivityViolation,
                target.span,
                format!(
                    "`{}` is passed `inout` in this statement, so it cannot also be assigned here",
                    root.text
                ),
            );
        }
        self.check_mutable(root);
        if matches!(target.kind, ExprKind::Name(_))
            && let Some(mut local) = self.locals.lookup_mut(&root.text)
        {
            local.sunk_at = None;
        }
    }

    fn check_mutable(&mut self, root: &Ident) {
        let Some(local) = self.locals.lookup(&root.text) else {
            return;
        };
        let name = &root.text;
        let (message, fix) = match local.binding {
            Binding::Var | Binding::Param(Mode::Inout | Mode::Sink) => return,
            Binding::Let { keyword } => (
                format!("`{name}` is declared with `let` and cannot change; declare it with `var`"),
                Some(Fix {
                    message: format!("declare `{name}` with `var`"),
                    edits: vec![Edit {
                        span: keyword,
                        replacement: "var".into(),
                    }],
                }),
            ),
            Binding::Param(Mode::Read) => (
                format!(
                    "parameter `{name}` is read-only; mark it `inout` to change the caller's value, or copy it into a `var`"
                ),
                None,
            ),
            Binding::LoopItem => (
                format!("loop item `{name}` cannot change; copy it into a `var`"),
                None,
            ),
            Binding::CaseValue => (
                format!(
                    "`{name}` is bound by a match case and cannot change; copy it into a `var`"
                ),
                None,
            ),
        };
        let mut diagnostic = diag(Code::ImmutableAssignment, root.span, message);
        diagnostic.fix = fix;
        self.diagnostics.push(diagnostic);
    }
}
