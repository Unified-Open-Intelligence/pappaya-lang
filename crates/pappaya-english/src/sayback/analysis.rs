use std::collections::{HashMap, HashSet};

use pappaya_syntax::ast::{BinOp, Expr, ExprKind, FnDef, Mode, Program, StmtKind, UnOp};

use crate::adjectives::{Use, not_in_an_adjective};
use crate::names::ADJECTIVE_SPLITTING_WORDS;

use super::builtins::{is_handle, is_said_as_a_plain_phrase, uses_handle};
use super::defs::{Defs, written_ret};
use super::infer::{Types, infer, key};
use super::tree::{all_stmts, call_of, exprs_in, is_call_to, name_uses, tried_call};
use super::ty::{BOOL, Ty};
use super::words::{accepts, plural_words, words_of};

pub(super) struct Analysis<'a> {
    pub(super) defs: Defs<'a>,
    types: Types,
    pub(super) helper: Option<&'a str>,
    adjectives: HashMap<&'a str, String>,
    pub(super) propagating: HashSet<&'a str>,
    pub(super) value_names: HashMap<Vec<String>, HashSet<String>>,
    pub(super) kind_names: HashMap<Vec<String>, HashSet<&'a str>>,
    pub(super) kind_plurals: HashMap<String, HashSet<&'a str>>,
    divisions: HashMap<u32, bool>,
}

impl<'a> Analysis<'a> {
    pub(super) fn new(program: &'a Program) -> Analysis<'a> {
        let defs = Defs::new(program);
        let types = infer(&defs);
        let mut analysis = Analysis {
            defs,
            types,
            helper: None,
            adjectives: HashMap::new(),
            propagating: HashSet::new(),
            value_names: HashMap::new(),
            kind_names: HashMap::new(),
            kind_plurals: HashMap::new(),
            divisions: HashMap::new(),
        };
        analysis.helper = analysis.find_helper(program);
        analysis.adjectives = analysis.find_adjectives();
        analysis.propagating = analysis.find_propagating();
        analysis.decide_names();
        analysis
    }

    pub(super) fn typing_divisions(mut self, divisions: HashMap<u32, bool>) -> Analysis<'a> {
        self.divisions = divisions;
        self
    }

    pub(super) fn whole_division(&self, expr: &Expr) -> Option<bool> {
        self.divisions.get(&expr.span.node).copied()
    }

    pub(super) fn type_of(&self, expr: &Expr) -> Option<&Ty> {
        self.types.get(&key(expr)).and_then(Option::as_ref)
    }

    pub(super) fn adjective(&self, name: &str) -> Option<&str> {
        self.adjectives.get(name).map(String::as_str)
    }

    pub(super) fn is_adjective(&self, name: &str) -> bool {
        self.adjectives.contains_key(name)
    }

    pub(super) fn is_helper(&self, name: &str) -> bool {
        self.helper == Some(name)
    }

    fn find_helper(&self, program: &Program) -> Option<&'a str> {
        self.defs
            .fns
            .iter()
            .find(|f| {
                crate::map::is_exact_helper(f, program) && self.only_hidden_reads(&f.name.text)
            })
            .map(|f| f.name.text.as_str())
    }

    fn only_hidden_reads(&self, helper: &str) -> bool {
        let bodies = || self.defs.fns.iter().map(|f| f.body.stmts.as_slice());
        let calls: Vec<*const Expr> = bodies()
            .flat_map(exprs_in)
            .filter(|e| is_call_to(e, helper))
            .map(key)
            .collect();
        let hidden: HashSet<*const Expr> = bodies()
            .flat_map(all_stmts)
            .filter_map(|stmt| match &stmt.kind {
                StmtKind::Let {
                    mutable: false,
                    ty: None,
                    value,
                    ..
                } => tried_call(value).filter(|(_, callee, _)| *callee == helper),
                _ => None,
            })
            .map(|(call, _, _)| key(call))
            .collect();
        !calls.is_empty() && calls.iter().all(|call| hidden.contains(call))
    }

    fn find_adjectives(&self) -> HashMap<&'a str, String> {
        let mut adjectives: HashMap<&'a str, String> = self
            .defs
            .fns
            .iter()
            .filter_map(|f| {
                let words = self.adjective_words(f)?;
                Some((f.name.text.as_str(), words.join(" ")))
            })
            .collect();
        loop {
            let unfit: Vec<&'a str> = self
                .defs
                .fns
                .iter()
                .filter(|f| {
                    adjectives.contains_key(f.name.text.as_str())
                        && !uses_only_what_an_adjective_may(f, &adjectives)
                })
                .map(|f| f.name.text.as_str())
                .collect();
            if unfit.is_empty() {
                return adjectives;
            }
            for name in unfit {
                adjectives.remove(name);
            }
        }
    }

    fn adjective_words(&self, f: &FnDef) -> Option<Vec<String>> {
        let adjective = f.name.text.strip_prefix("is_")?;
        let [param] = f.params.as_slice() else {
            return None;
        };
        let returns_bool = written_ret(f).is_some_and(|ty| ty.is_plain(BOOL));
        let reads_only = param.mode == Mode::Read;
        if param.name.text != "it"
            || !reads_only
            || !returns_bool
            || !returns_condition(f)
            || is_handle(&param.ty.name.text)
        {
            return None;
        }
        let words = words_of(adjective);
        let clear = accepts(&words, false)
            && !words
                .iter()
                .any(|word| ADJECTIVE_SPLITTING_WORDS.contains(&word.as_str()))
            && format!("is_{}", words.join("_")) == f.name.text
            && !self.shares_words(f, &words);
        clear.then_some(words)
    }

    fn shares_words(&self, adjective: &FnDef, words: &[String]) -> bool {
        let same = |name: &str| words_of(name) == words;
        let in_other_fn = self
            .defs
            .fns
            .iter()
            .filter(|g| !std::ptr::eq(**g, adjective))
            .any(|g| {
                same(&g.name.text)
                    || g.params.iter().any(|p| same(&p.name.text))
                    || name_uses(&g.body.stmts).into_iter().any(same)
            });
        in_other_fn
            || self.defs.consts.iter().any(|c| same(&c.name.text))
            || self.defs.option_owners.keys().any(|option| same(option))
    }

    pub(super) fn io_stopping(&self, f: &FnDef, propagating: &HashSet<&str>) -> bool {
        exprs_in(&f.body.stmts)
            .into_iter()
            .any(|expr| self.stops_on_io(expr, propagating))
    }

    fn stops_on_io(&self, expr: &Expr, propagating: &HashSet<&str>) -> bool {
        let ExprKind::Try(inner) = &expr.kind else {
            return false;
        };
        match call_of(inner) {
            Some((callee, _)) => {
                (uses_handle(callee) && self.defs.function(callee).is_none())
                    || self.is_helper(callee)
                    || propagating.contains(callee)
            }
            None => self.type_of(inner).is_some_and(Ty::fails_with_io),
        }
    }

    fn find_propagating(&self) -> HashSet<&'a str> {
        let candidates: Vec<&'a FnDef> = self
            .defs
            .fns
            .iter()
            .copied()
            .filter(|f| {
                written_ret(f).is_some_and(|ty| {
                    ty.fails_with_io() && !ty.arg(0).is_some_and(|ok| ok.is_result())
                }) && !self.is_helper(&f.name.text)
            })
            .collect();
        let mut propagating = HashSet::new();
        let mut changed = true;
        while changed {
            changed = false;
            for f in &candidates {
                let name = f.name.text.as_str();
                if !propagating.contains(name) && self.io_stopping(f, &propagating) {
                    propagating.insert(name);
                    changed = true;
                }
            }
        }
        propagating
    }

    fn decide_names(&mut self) {
        let mut values: HashMap<Vec<String>, HashSet<String>> = HashMap::new();
        let mut add = |name: &str| {
            values
                .entry(words_of(name))
                .or_default()
                .insert(name.to_string());
        };
        for f in &self.defs.fns {
            let name = f.name.text.as_str();
            if self.adjectives.contains_key(name) {
                add(name.strip_prefix("is_").unwrap_or(name));
            } else if !self.is_helper(name) && name != "main" {
                add(name);
            }
            f.params.iter().for_each(|p| add(&p.name.text));
            name_uses(&f.body.stmts).into_iter().for_each(&mut add);
        }
        self.defs.consts.iter().for_each(|c| add(&c.name.text));
        for def in self.defs.structs.values() {
            def.fields.iter().for_each(|(field, _)| add(&field.text));
        }
        for (option, owners) in &self.defs.option_owners {
            for owner in owners {
                values
                    .entry(words_of(option))
                    .or_default()
                    .insert(format!("{owner}.{option}"));
            }
        }
        self.value_names = values;
        for kind in self.defs.kind_names() {
            let words = words_of(kind);
            let plural = plural_words(&words);
            self.kind_names.entry(words).or_default().insert(kind);
            self.kind_plurals.entry(plural).or_default().insert(kind);
        }
    }
}

fn uses_only_what_an_adjective_may(f: &FnDef, adjectives: &HashMap<&str, String>) -> bool {
    exprs_in(&f.body.stmts)
        .into_iter()
        .all(|expr| not_in_an_adjective(use_of(expr, adjectives)).is_none())
}

fn use_of(expr: &Expr, adjectives: &HashMap<&str, String>) -> Use {
    match &expr.kind {
        ExprKind::Name(name) if name.text == "it" => Use::It,
        ExprKind::Name(_) => Use::Local,
        ExprKind::Constant(_) => Use::Constant,
        ExprKind::Variant { .. } => Use::Option,
        ExprKind::Call { callee, .. } if is_said_as_a_plain_phrase(&callee.text) => Use::Phrase,
        ExprKind::Call { callee, .. } if adjectives.contains_key(callee.text.as_str()) => {
            Use::Adjective
        }
        ExprKind::Call { .. } => Use::Procedure,
        _ => Use::Phrase,
    }
}

fn returns_condition(f: &FnDef) -> bool {
    let [stmt] = f.body.stmts.as_slice() else {
        return false;
    };
    let StmtKind::Return(Some(value)) = &stmt.kind else {
        return false;
    };
    matches!(
        value.kind,
        ExprKind::Binary {
            op: BinOp::Equality(_) | BinOp::Compare(_) | BinOp::Logic(_),
            ..
        } | ExprKind::Unary { op: UnOp::Not, .. }
            | ExprKind::Call { .. }
    )
}
