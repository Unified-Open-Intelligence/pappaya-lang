use std::collections::{HashMap, HashSet};

use pappaya_diag::Span;
use pappaya_syntax::ast::{
    EnumDef, ExprKind, FnDef, Item, Lit, Stmt, StmtKind, StructDef, Wrapper,
};
use pappaya_syntax::deep;

use super::analysis::Analysis;
use super::builtins::is_handle;
use super::defs::{returns, written_ret};
use super::runs::{Found, Run};
use super::sentences::{Role, Sent, number};
use super::tree::{inner_blocks, is_unit_lit, mentions, name_uses, positions_simple, root_name};
use super::ty::Ty;
use super::words::join;
use crate::map::span_sentence;

pub(super) struct Speaker<'a> {
    pub(super) an: &'a Analysis<'a>,
    pub(super) current: Option<&'a FnDef>,
    pub(super) items: HashSet<&'a str>,
    pub(super) bound: HashSet<&'a str>,
    pub(super) args_param: Option<&'a str>,
    uses: HashMap<&'a str, usize>,
    shapes: Vec<(Run, u128, *const Stmt)>,
    chapter_of: Option<&'a [usize]>,
    said_at: Vec<usize>,
}

impl<'a> Speaker<'a> {
    pub(super) fn new(an: &'a Analysis<'a>) -> Speaker<'a> {
        Speaker {
            an,
            current: None,
            items: HashSet::new(),
            bound: HashSet::new(),
            args_param: None,
            uses: HashMap::new(),
            shapes: Vec::new(),
            chapter_of: None,
            said_at: Vec::new(),
        }
    }

    pub(super) fn in_chapters(an: &'a Analysis<'a>, chapter_of: &'a [usize]) -> Speaker<'a> {
        Speaker {
            chapter_of: Some(chapter_of),
            ..Speaker::new(an)
        }
    }

    pub(super) fn program(self) -> Vec<String> {
        self.placed()
            .into_iter()
            .flat_map(|(_, said)| said)
            .collect()
    }

    pub(super) fn placed(mut self) -> Vec<(Span, Vec<String>)> {
        let mut out = Vec::new();
        for item in self.an.defs.items {
            let said = self.item(item);
            self.said_at
                .extend(said.iter().filter_map(|(span, _)| span_sentence(*span)));
            out.extend(said);
        }
        out
    }

    fn item(&mut self, item: &'a Item) -> Vec<(Span, Vec<String>)> {
        match item {
            Item::Const(def) => vec![(
                def.span,
                vec![format!(
                    "The {} is {}.",
                    self.an.say_const(&def.name.text),
                    self.whole(&def.value)
                )],
            )],
            Item::Struct(def) => vec![(def.span, vec![self.record(def)])],
            Item::Enum(def) => vec![(def.span, vec![self.choices(def)])],
            Item::Function(def) => self.function(def),
        }
    }

    fn record(&self, def: &StructDef) -> String {
        let kind = self.an.kind(&Ty::plain(&def.name.text));
        if def.fields.is_empty() {
            return format!("Each {kind} has no fields.");
        }
        let fields: Vec<String> = def
            .fields
            .iter()
            .map(|(name, ty)| {
                let field_kind = self.an.kind(&Ty::written(ty));
                format!("{} ({field_kind})", self.an.say_value_name(&name.text))
            })
            .collect();
        format!("Each {kind} has: {}.", join(&fields, "and"))
    }

    fn choices(&self, def: &EnumDef) -> String {
        let kind = self.an.kind(&Ty::plain(&def.name.text));
        let options: Vec<String> = def
            .variants
            .iter()
            .map(|variant| {
                let said = self.an.say_option(&def.name.text, &variant.name.text);
                if variant.payload.is_empty() {
                    return said;
                }
                let kinds: Vec<String> = variant
                    .payload
                    .iter()
                    .map(|ty| self.an.kind(&Ty::written(ty)))
                    .collect();
                format!("{said} ({})", join(&kinds, "and"))
            })
            .collect();
        format!("Each {kind} is one of: {}.", join(&options, "or"))
    }

    fn function(&mut self, f: &'a FnDef) -> Vec<(Span, Vec<String>)> {
        self.current = Some(f);
        self.items.clear();
        self.bound.clear();
        self.args_param = None;
        let name = f.name.text.as_str();
        if self.an.is_helper(name) {
            return Vec::new();
        }
        if let Some(adjective) = self.an.adjective(name) {
            return self
                .adjective(f, adjective)
                .map(|said| (f.span, vec![said]))
                .into_iter()
                .collect();
        }
        self.collect_runs(f);
        if name == "main" {
            return self.main(f);
        }
        let mut out = vec![self.procedure_head(f)];
        let body = self.block(self.trimmed(f));
        let body = if body.is_empty() {
            vec![Sent::do_nothing()]
        } else {
            body
        };
        out.extend(number(&body, Some("")));
        vec![(f.span, out)]
    }

    fn adjective(&mut self, f: &'a FnDef, adjective: &str) -> Option<String> {
        self.items.insert("it");
        let kind = self.an.kind(&Ty::written(&f.params.first()?.ty));
        let StmtKind::Return(Some(cond)) = &f.body.stmts.first()?.kind else {
            return None;
        };
        Some(format!(
            "Each {kind} is {adjective} when {}.",
            self.cond(cond)
        ))
    }

    fn main(&mut self, f: &'a FnDef) -> Vec<(Span, Vec<String>)> {
        self.args_param = f
            .params
            .iter()
            .rfind(|p| Ty::written(&p.ty) == Ty::list_of_text())
            .map(|p| p.name.text.as_str());
        let gives_back_at = f.ret.as_ref().map_or(f.span, |ret| ret.span);
        let gives_back = self
            .program_gives_back(f)
            .map(|said| (gives_back_at, vec![said]));
        self.said_at.extend(
            gives_back
                .iter()
                .filter_map(|(span, _)| span_sentence(*span)),
        );
        let statements = self
            .placed_block(self.trimmed(f))
            .into_iter()
            .map(|(span, said)| (span, number(&said, None)));
        gives_back.into_iter().chain(statements).collect()
    }

    fn procedure_head(&self, f: &FnDef) -> String {
        let mut head = format!("To {}", self.an.say_proc(&f.name.text));
        let params: Vec<String> = f
            .params
            .iter()
            .filter(|p| !is_handle(&p.ty.name.text))
            .map(|p| {
                let change = match p.mode.keyword() {
                    Some("inout") => ", changed",
                    Some("sink") => ", taken",
                    _ => "",
                };
                let kind = self.an.kind(&Ty::written(&p.ty));
                format!("{} ({kind}{change})", self.an.say_value_name(&p.name.text))
            })
            .collect();
        if !params.is_empty() {
            head += &format!(" using {}", join(&params, "and"));
        }
        if let Some(ret) = written_ret(f).filter(|ret| !ret.is_plain(super::ty::UNIT)) {
            if !self.an.propagating.contains(f.name.text.as_str()) {
                head += &format!(", giving {}", self.an.kind(&ret));
            } else if let Some(ok) = ret.arg(0).filter(|ok| !ok.is_plain(super::ty::UNIT)) {
                head += &format!(", giving {}", self.an.kind(&ok));
            }
        }
        head + ":"
    }

    fn program_gives_back(&self, f: &FnDef) -> Option<String> {
        let ret = returns(f);
        let would = if self.an.io_stopping(f, &self.an.propagating) {
            Ty::unit_or_io_error()
        } else {
            Ty::plain(super::ty::UNIT)
        };
        (ret != would || gives_back_in(&f.body.stmts))
            .then(|| format!("The program gives back {}.", self.an.kind(&ret)))
    }

    fn trimmed(&self, f: &'a FnDef) -> &'a [Stmt] {
        let stmts = f.body.stmts.as_slice();
        let Some((last, before)) = stmts.split_last() else {
            return stmts;
        };
        let ends_ok_unit = matches!(&last.kind, StmtKind::Return(Some(value))
            if matches!(&value.kind, ExprKind::Wrapped { wrapper: Wrapper::Ok, value } if is_unit_lit(value)));
        let gives_unit_result = written_ret(f).is_some_and(|ret| ret.ok_is_unit());
        if gives_unit_result && ends_ok_unit && falls_through(before) {
            before
        } else {
            stmts
        }
    }

    fn collect_runs(&mut self, f: &'a FnDef) {
        self.uses.clear();
        for name in name_uses(&f.body.stmts) {
            *self.uses.entry(name).or_default() += 1;
        }
        let list_of_text = Ty::list_of_text();
        for p in &f.params {
            let unwritten = is_handle(&p.ty.name.text)
                || (f.name.text == "main" && Ty::written(&p.ty) == list_of_text);
            if unwritten {
                self.uses.remove(p.name.text.as_str());
            }
        }
        self.shapes.clear();
        self.collect_shapes(&f.body.stmts);
    }

    fn collect_shapes(&mut self, block: &[Stmt]) {
        for at in 0..block.len() {
            for run in Run::ALL {
                if let Some(found) = run.find(block, at) {
                    self.shapes
                        .push((run, found.k(), std::ptr::from_ref(&block[at])));
                }
            }
            for inner in inner_blocks(&block[at]) {
                deep(|| self.collect_shapes(inner));
            }
        }
    }

    fn uses_of(&self, name: &str) -> usize {
        self.uses.get(name).copied().unwrap_or(0)
    }

    fn run_allowed(&self, run: Run, found: &Found<'_>, first: &Stmt) -> bool {
        let k = found.k();
        if k < 1 {
            return false;
        }
        let exact = run
            .hidden()
            .iter()
            .all(|(stem, count)| self.uses_of(&format!("{stem}_{k}")) == *count);
        let smaller_taken = (1..k).all(|j| {
            run.hidden()
                .iter()
                .any(|(stem, _)| self.uses_of(&format!("{stem}_{j}")) > 0)
        });
        exact && smaller_taken && !self.later_smaller(run, k, first) && run_specific(found)
    }

    fn later_smaller(&self, run: Run, k: u128, first: &Stmt) -> bool {
        let first = std::ptr::from_ref(first);
        let Some(at) = self
            .shapes
            .iter()
            .position(|(kind, _, stmt)| *stmt == first && *kind == run)
        else {
            return false;
        };
        self.shapes[at + 1..]
            .iter()
            .any(|(kind, other, _)| *kind == run && *other < k)
    }

    pub(super) fn run_at(&mut self, stmts: &'a [Stmt], at: usize) -> Option<(Sent, usize)> {
        if let Some(ask) = self
            .ask(stmts, at)
            .filter(|_| self.joins(&stmts[at..at + 2]))
        {
            return Some((ask, 2));
        }
        Run::ALL.into_iter().find_map(|run| {
            let found = run.find(stmts, at)?;
            (self.run_allowed(run, &found, &stmts[at]) && self.joins(&stmts[at..at + run.size()]))
                .then(|| (self.run_sentence(found), run.size()))
        })
    }

    fn joins(&self, run: &[Stmt]) -> bool {
        let Some(chapter_of) = self.chapter_of else {
            return true;
        };
        let sentence = |stmt: Option<&Stmt>| stmt.and_then(|stmt| span_sentence(stmt.span));
        let (Some(first), Some(last)) = (sentence(run.first()), sentence(run.last())) else {
            return true;
        };
        chapter_of[first] == chapter_of[last]
            && !self
                .said_at
                .iter()
                .any(|said| first < *said && *said < last)
    }

    fn run_sentence(&mut self, found: Found<'a>) -> Sent {
        match found {
            Found::Counting {
                item,
                from,
                to,
                steps,
                ..
            } => {
                self.items.insert(item);
                let note = match (&from.kind, &to.kind) {
                    (ExprKind::Lit(Lit::Int(a)), ExprKind::Lit(Lit::Int(b))) if a > b => format!(
                        "(nothing runs because {} is more than {})",
                        self.whole(from),
                        self.whole(to)
                    ),
                    _ => "(both ends included and worked out once)".to_string(),
                };
                let head = format!(
                    "For each {} from {} to {} {note}",
                    self.an.say_value_name(item),
                    self.whole(from),
                    self.whole(to)
                );
                let body = self.steps(steps);
                Sent::owning(head, Role::Owner, body)
            }
            Found::Number {
                text,
                fallback,
                local,
                ..
            } => {
                let (verb, link) = if local.mutable {
                    ("Start", "at")
                } else {
                    ("Let", "be")
                };
                let kind = local
                    .ty
                    .map(|ty| format!(" ({})", self.an.kind(&Ty::written(ty))))
                    .unwrap_or_default();
                Sent::plain(format!(
                    "{verb} {}{kind} {link} the number written in {}, or {} if there is none",
                    self.local(&local.name.text),
                    self.slot(text),
                    self.slot(fallback)
                ))
            }
            Found::Add { value, place, .. } => Sent::plain(format!(
                "Add {} to {}",
                self.whole(value),
                self.whole(place)
            )),
        }
    }

    pub(super) fn steps(&mut self, stmts: &'a [Stmt]) -> Vec<Sent> {
        let body = self.block(stmts);
        if body.is_empty() {
            vec![Sent::do_nothing()]
        } else {
            body
        }
    }

    pub(super) fn local(&self, name: &str) -> String {
        let said = self.an.say_value_name(name);
        if self.items.contains(name) || self.bound.contains(name) {
            said
        } else {
            format!("the {said}")
        }
    }

    pub(super) fn is_adjective_fn(&self) -> bool {
        self.current
            .is_some_and(|f| self.an.is_adjective(&f.name.text))
    }

    pub(super) fn current_ret(&self) -> Option<Ty> {
        self.current.and_then(written_ret)
    }
}

fn run_specific(found: &Found<'_>) -> bool {
    match found {
        Found::Add { value, place, .. } => {
            positions_simple(place) && mentions(value, root_name(place))
        }
        _ => true,
    }
}

fn gives_back_in(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|stmt| match &stmt.kind {
        StmtKind::Return(Some(value)) => !matches!(&value.kind,
            ExprKind::Wrapped { wrapper: Wrapper::Ok, value } if is_unit_lit(value)),
        StmtKind::If { arms, otherwise } => {
            arms.iter().any(|(_, body)| gives_back_in(&body.stmts))
                || otherwise
                    .as_ref()
                    .is_some_and(|body| gives_back_in(&body.stmts))
        }
        StmtKind::While { body, .. } | StmtKind::For { body, .. } => gives_back_in(&body.stmts),
        StmtKind::Match { cases, .. } => cases.iter().any(|case| gives_back_in(&case.body.stmts)),
        _ => false,
    })
}

fn falls_through(stmts: &[Stmt]) -> bool {
    stmts.iter().all(|stmt| deep(|| stmt_falls_through(stmt)))
}

fn stmt_falls_through(stmt: &Stmt) -> bool {
    match &stmt.kind {
        StmtKind::Return(_) => false,
        StmtKind::If {
            arms,
            otherwise: Some(otherwise),
        } => {
            arms.iter().any(|(_, body)| falls_through(&body.stmts))
                || falls_through(&otherwise.stmts)
        }
        StmtKind::Match { cases, .. } => cases.iter().any(|case| falls_through(&case.body.stmts)),
        _ => true,
    }
}
