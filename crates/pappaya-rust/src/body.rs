use pappaya_check::resolved::{
    Block, Case, Expr, ExprKind, Lit, LocalId, Mode, Pattern, Place, Stmt, Ty,
};
use pappaya_diag::Span;

use crate::code::pattern_literal;
use crate::exprs::Access;
use crate::flow::{Flow, is_true, reassigns_itself};
use crate::map::Writer;
use crate::moves::Moves;
use crate::names::rust_name;
use crate::settle::Settled;
use crate::types::{Definition, RUNTIME as RT, Types};
use crate::usage::Usage;

pub struct Local {
    pub name: String,
    pub access: Access,
    pub ty: Ty,
}

pub struct Body<'t, 'p> {
    pub types: &'t Types<'p>,
    pub locals: Vec<Local>,
    pub usage: Usage,
    pub moves: Moves,
    pub flow: Flow<'t, 'p>,
}

fn anchor(statement: &Stmt) -> Option<Span> {
    match statement {
        Stmt::Let { value, .. } | Stmt::Assign { value, .. } | Stmt::Expr(value) => {
            Some(value.span)
        }
        Stmt::Return { value, span } => Some(value.as_ref().map_or(*span, |value| value.span)),
        Stmt::If { arms, .. } => arms.first().map(|(condition, _)| condition.span),
        Stmt::While { condition, .. } => Some(condition.span),
        Stmt::For { list, .. } => Some(list.span),
        Stmt::Match { scrutinee, .. } => Some(scrutinee.span),
    }
}

impl<'t, 'p> Body<'t, 'p> {
    pub fn new(types: &'t Types<'p>, settled: Settled<'p>) -> Body<'t, 'p> {
        let function = settled.function();
        let locals: Vec<Local> = function
            .variables
            .iter()
            .enumerate()
            .map(|(position, variable)| {
                let access = match function.modes.get(position) {
                    Some(Mode::Read) if !Types::is_copy(&variable.ty) => Access::Shared,
                    Some(Mode::Inout) => Access::Exclusive,
                    _ => Access::Owned,
                };
                Local {
                    name: rust_name(&variable.name),
                    access,
                    ty: variable.ty.clone(),
                }
            })
            .collect();
        let flow = Flow::new(types, settled);
        let owned: Vec<bool> = locals
            .iter()
            .map(|local| local.access == Access::Owned)
            .collect();
        Body {
            types,
            locals,
            usage: Usage::of(&flow, &function.body),
            moves: Moves::of(&flow, &owned, &function.body),
            flow,
        }
    }

    pub fn binding(&self, local: LocalId) -> String {
        let slot = &self.locals[local.0];
        if !self.usage.is_named(local) {
            "_".into()
        } else if slot.access == Access::Owned && self.usage.is_changed(local) {
            format!("mut {}", slot.name)
        } else {
            slot.name.clone()
        }
    }

    pub fn parameter(&self, local: LocalId, mode: Mode) -> String {
        let slot = &self.locals[local.0];
        let ty = self.types.rust(&slot.ty);
        let shown = match (mode, slot.access) {
            (Mode::Inout, _) => format!("&mut {ty}"),
            (_, Access::Shared) => format!("&{ty}"),
            _ => ty,
        };
        format!("{}: {shown}", self.binding(local))
    }

    fn head(&self, expr: &Expr) -> String {
        self.value(expr).in_head()
    }

    pub fn block(&self, out: &mut Writer, block: &Block) {
        for statement in self.flow.live(block) {
            self.statement(out, statement);
        }
    }

    fn statement(&self, out: &mut Writer, statement: &Stmt) {
        out.map_to(anchor(statement));
        match statement {
            Stmt::Let { local, value } => {
                let ty = self.types.rust(&self.locals[local.0].ty);
                out.line(&format!(
                    "let {}: {ty} = {};",
                    self.binding(*local),
                    self.value(value).text
                ));
            }
            Stmt::Assign { target, value } if reassigns_itself(target, value) => {}
            Stmt::Assign { target, value } => self.assign(out, target, value),
            Stmt::Return {
                value: Some(value), ..
            } => out.line(&format!("return {};", self.value(value).text)),
            Stmt::Return { value: None, .. } => out.line("return;"),
            Stmt::If {
                arms,
                otherwise,
                otherwise_at,
            } => {
                for (position, (condition, body)) in arms.iter().enumerate() {
                    out.map_to(Some(condition.span));
                    let head = format!("if {} {{", self.head(condition));
                    if position == 0 {
                        out.open(&head);
                    } else {
                        out.reopen(&format!("}} else {head}"));
                    }
                    self.block(out, body);
                }
                if !otherwise.is_empty() {
                    out.map_to(*otherwise_at);
                    out.reopen("} else {");
                    self.block(out, otherwise);
                }
                out.close("}");
            }
            Stmt::While { condition, body } => {
                if is_true(condition) {
                    out.open("loop {");
                } else {
                    out.open(&format!("while {} {{", self.head(condition)));
                }
                self.block(out, body);
                out.close("}");
            }
            Stmt::For { list, .. } if self.flow.diverges(list) => {
                out.line(&self.never(list));
            }
            Stmt::For { item, list, body } => match self.flow.loop_body(*item, list, body) {
                Some(body) => {
                    out.open(&format!(
                        "for {} in {} {{",
                        self.binding(*item),
                        self.head(list)
                    ));
                    self.block(out, body);
                    out.close("}");
                }
                None => out.line(&format!("for _ in {} {{}}", self.head(list))),
            },
            Stmt::Match { scrutinee, cases } => self.match_statement(out, scrutinee, cases),
            Stmt::Expr(expr) => {
                let value = self.value(expr).text;
                if matches!(expr.kind, ExprKind::Call { .. }) && expr.ty == Ty::Unit {
                    out.line(&format!("{value};"));
                } else {
                    out.line(&format!("let _ = {value};"));
                }
            }
        }
    }

    fn assign(&self, out: &mut Writer, target: &Place, assigned: &Expr) {
        let temps = self.index_temps(target);
        let value = self.value(assigned).text;
        if temps.is_empty() {
            let place = self.place_steps(target, &[], true);
            if self.moves.stores_back(assigned) {
                out.line(&format!("{} = {value};", place.text));
            } else if self.locals[target.root.0].access == Access::Owned {
                out.line(&format!("*{} = {value};", place.borrowed_mut()));
            } else {
                out.line(&format!("{} = {value};", place.text));
            }
            return;
        }
        out.open("{");
        for temp in &temps {
            out.line(&temp.line);
        }
        out.line(&format!(
            "let _ = {};",
            self.place_steps(target, &temps, false).borrowed()
        ));
        out.line(&format!(
            "{} = {value};",
            self.place_steps(target, &temps, true).text
        ));
        out.close("}");
    }

    fn bind(&self, bind: Option<LocalId>) -> String {
        match bind {
            Some(local) if self.usage.is_named(local) => self.locals[local.0].name.clone(),
            _ => "_".into(),
        }
    }

    fn match_statement(&self, out: &mut Writer, scrutinee: &Expr, cases: &[Case]) {
        if self.flow.diverges(scrutinee) {
            out.line(&self.never(scrutinee));
            return;
        }
        let ty = self.flow.ty(scrutinee);
        let value = self.value(scrutinee);
        let head = match ty {
            Ty::Str => value.suffixed(".as_str()").in_head(),
            _ => value.in_head(),
        };
        out.open(&format!("match {head} {{"));
        for case in self.flow.reachable(scrutinee, cases) {
            out.map_to(Some(case.span));
            let pattern = self.pattern(&case.pattern);
            if let Some(local) = self.flow.never_bound(&case.pattern) {
                let name = &self.locals[local.0].name;
                out.line(&format!("{pattern} => {RT}::never({name}),"));
                continue;
            }
            out.open(&format!("{pattern} => {{"));
            for unboxed in self.unboxed(&case.pattern) {
                out.line(&format!("let {unboxed} = *{unboxed};"));
            }
            self.block(out, &case.body);
            out.close("}");
        }
        out.close("}");
    }

    fn pattern(&self, pattern: &Pattern) -> String {
        match pattern {
            Pattern::Wildcard => "_".into(),
            Pattern::Literal(literal @ Lit::Float(_)) => {
                format!("v_ if v_ == {}", pattern_literal(literal))
            }
            Pattern::Literal(literal) => pattern_literal(literal),
            Pattern::None => "None".into(),
            Pattern::Wrapped { wrapper, bind } => {
                format!("{}({})", wrapper.name(), self.bind(*bind))
            }
            Pattern::Variant {
                declared,
                option,
                binds,
            } => {
                let choice = self.types.program().choice(declared);
                let rust_path = format!(
                    "{}::{}",
                    self.types.choice_name(declared),
                    rust_name(&choice.options[*option])
                );
                if binds.is_empty() {
                    rust_path
                } else {
                    let names: Vec<String> = binds.iter().map(|bind| self.bind(*bind)).collect();
                    format!("{rust_path}({})", names.join(", "))
                }
            }
        }
    }

    fn unboxed(&self, pattern: &Pattern) -> Vec<String> {
        let Pattern::Variant {
            declared,
            option,
            binds,
        } = pattern
        else {
            return Vec::new();
        };
        binds
            .iter()
            .enumerate()
            .filter(|(position, _)| {
                self.types
                    .is_boxed(Definition::Choice(declared.position()), *option, *position)
            })
            .filter_map(|(_, bind)| match bind {
                Some(local) if self.usage.is_named(*local) => {
                    Some(self.locals[local.0].name.clone())
                }
                _ => None,
            })
            .collect()
    }
}
