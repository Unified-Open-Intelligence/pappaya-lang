use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::adjectives::{Use, not_in_an_adjective};
use crate::defs::{
    DefKind, adjective_ctx, adjective_head, choice, constant, def_kind, head_end, kind_head,
    proc_info, procedure_head, record,
};
use crate::diagnose::{failure, nearest_shapes};
use crate::fix::Meter;
use crate::forms::{Forms, Reading, Spot, semicolon_parts};
use crate::ir::{self, Arm, Bound, Case, Cond, Node, Pat, Stmt, Val};
use crate::lex::{Tok, lex};
use crate::names::{lower_name, program_names_first};
#[cfg(feature = "test-measures")]
use crate::reader::Measures;
use crate::reader::{Budget, Reader};
use crate::readings::{Stretch, conds_in, every_cond};
use crate::refusal::{GCode, Refusal};
use crate::scope::{Area, Ctx, Globals, NameToks, name_tokens, quoted_key};
use crate::tally::{Stage, Tally};
use crate::text::{Sentence, Text};
use crate::tree::{OWNS_STEPS, Step, build, in_one_chapter};

struct Walker<'t> {
    text: &'t Text,
    toks: Vec<Vec<Tok>>,
    tally: Tally,
    before: BTreeMap<usize, usize>,
    budgets: Vec<Rc<Budget>>,
    reported: Vec<bool>,
}

impl<'t> Walker<'t> {
    fn sentence(&self, id: usize) -> &'t Sentence {
        &self.text.sentences[id]
    }

    fn refuse_colon(&mut self, id: usize) {
        let toks = &self.toks[id];
        let message = colon_message(toks, true);
        self.refuse(GCode::G0007, id, message);
    }

    fn reader<'a, 'g>(&self, id: usize, toks: &'a [Tok], ctx: &'a Ctx<'g>) -> Reader<'a, 'g> {
        Reader::sharing(toks, ctx, Rc::clone(&self.budgets[id]), 0)
    }

    fn next(&mut self, stage: Stage) {
        for id in 0..self.budgets.len() {
            self.overran(id);
        }
        self.tally.at(stage);
    }

    fn open(&self, id: usize) -> bool {
        !self.tally.full() && !self.tally.closed(id) && !self.tally.owner_closed(id)
    }

    fn refuse_owning_nothing(&mut self, step: &Step) {
        if step.owns_nothing {
            self.refuse(GCode::G0007, step.sentence, OWNS_STEPS);
        }
    }

    fn overran(&mut self, id: usize) -> bool {
        let Some(overrun) = self.budgets[id].overrun() else {
            return false;
        };
        if !std::mem::replace(&mut self.reported[id], true) {
            let refusal = overrun.refusal(self.sentence(id));
            self.tally.push(refusal);
        }
        true
    }

    fn stretch(&self, id: usize) -> Stretch<'_> {
        Stretch {
            sentence: self.sentence(id),
            toks: &self.toks[id],
            budget: &self.budgets[id],
        }
    }

    fn refuse_meanings(&mut self, id: usize, message: &str, readings: Vec<String>) {
        let mut refusal = Refusal::at_sentence(GCode::G0002, self.sentence(id), message);
        refusal.readings = readings;
        self.tally.push(refusal);
    }

    fn refuse(&mut self, code: GCode, id: usize, message: impl Into<String>) {
        let sentence = self.sentence(id);
        let mut refusal = Refusal::at_sentence(code, sentence, message);
        if code == GCode::G0001 {
            refusal.shapes = nearest_shapes(&self.toks[id]);
        }
        self.tally.push(refusal);
    }
}

const MORE_THAN_ONE_MEANING: &str = "this sentence has more than one meaning";
const RENAME_FILE: &str = "rename_file";

const CASE_WITH_MORE_THAN_ONE_MEANING: &str = "this case has more than one meaning";

fn conds_of_reading(reading: &Reading) -> Vec<&Cond> {
    match reading {
        Reading::Stmt(stmt)
        | Reading::Otherwise(Some(stmt))
        | Reading::Case(_, Some(stmt))
        | Reading::OtherwiseCase(Some(stmt)) => conds_in(stmt),
        Reading::Otherwise(None) | Reading::Case(_, None) | Reading::OtherwiseCase(None) => {
            Vec::new()
        }
    }
}

fn owned_names(globals: &Globals) -> impl Fn(&str) -> bool + '_ {
    move |key: &str| {
        globals.constants.contains_key(key)
            || globals.adjectives.contains_key(key)
            || globals.options.contains_key(key)
            || globals.procs.contains_key(key)
    }
}

#[derive(Clone, Copy)]
struct Piece<'t> {
    id: usize,
    part: (usize, usize),
    toks: &'t [Tok],
    step: &'t Step,
    list_spot: Spot,
    spot: Spot,
}

fn pieces(r: &Reader<'_, '_>, colon: bool) -> Vec<(usize, usize)> {
    let n = r.toks.len();
    let parts = if r.is(0, "if") && !colon {
        semicolon_parts(r, 0, n)
    } else {
        Vec::new()
    };
    match parts.as_slice() {
        [_, (second, _)] if r.is(*second, "otherwise") => parts,
        _ => vec![(0, n)],
    }
}

fn piece_spot(index: usize, count: usize, spot: Spot) -> Spot {
    if index == 0 && count > 1 {
        Spot::Sentence
    } else {
        spot
    }
}

struct Readings {
    all: Vec<Reading>,
    too_many: bool,
}

impl Readings {
    fn of(forms: &Forms<'_, '_>) -> Readings {
        Readings {
            all: forms.readings(),
            too_many: forms.too_many_readings(),
        }
    }

    fn reads(&self) -> bool {
        !self.all.is_empty()
    }
}

fn case_readings(forms: &Forms<'_, '_>) -> Readings {
    let all = forms
        .readings()
        .into_iter()
        .filter(|r| matches!(r, Reading::Case(..) | Reading::OtherwiseCase(..)))
        .collect();
    Readings {
        all,
        too_many: forms.too_many_readings(),
    }
}

const MAIN_FILE: usize = 0;

const OPTIONS_ON_THE_LINE: &str = "a choice's options follow one of on the same line, not as steps";
pub(crate) fn colon_message(toks: &[Tok], may_hold_options: bool) -> &'static str {
    let word = |at: usize, wanted: &str| matches!(toks.get(at), Some(Tok::Word(w)) if w.eq_ignore_ascii_case(wanted));
    let last_words = toks.len().saturating_sub(3)..toks.len();
    let choice_head = may_hold_options
        && last_words
            .clone()
            .any(|at| word(at, "one") && word(at + 1, "of"));
    if choice_head {
        OPTIONS_ON_THE_LINE
    } else if word(0, "if") || word(0, "otherwise") {
        STEP_ON_ITS_OWN_LINE
    } else if word(0, "for") || word(0, "while") {
        LOOP_STEP_ON_THIS_LINE
    } else {
        NO_COLON_HERE
    }
}

const NO_COLON_HERE: &str = "only an if, an Otherwise, a for each, a while, a depending on, a case or a procedure ends with a colon, and this sentence is none of them";
const LOOP_STEP_ON_THIS_LINE: &str =
    "this loop says its step on this line, so it ends with a full stop and owns no numbered steps";
const STEP_ON_ITS_OWN_LINE: &str = "this if or Otherwise says its step on its own line, so it ends with a full stop and owns no numbered steps";

fn sentence_before(steps: &[Step], before: &mut BTreeMap<usize, usize>) {
    for pair in steps.windows(2) {
        before.insert(pair[1].sentence, pair[0].sentence);
    }
    for step in steps {
        sentence_before(&step.children, before);
    }
}

pub struct Walked {
    #[cfg(feature = "test-measures")]
    pub first_measures: Option<Measures>,
    pub program: ir::Program,
    pub levels: Vec<BTreeMap<usize, usize>>,
    pub tally: Tally,
}

pub fn walk(text: &Text, meter: Option<&Rc<Meter>>, tally: Tally) -> Walked {
    let (program, budgets, tally) = walked(text, meter, tally);
    Walked {
        #[cfg(feature = "test-measures")]
        first_measures: budgets.first().map(|budget| budget.measures()),
        program,
        levels: budgets.iter().map(|budget| budget.levels()).collect(),
        tally,
    }
}

#[cfg(feature = "test-measures")]
pub fn measures(text: &Text, tally: Tally) -> Vec<Measures> {
    walked(text, None, tally)
        .1
        .iter()
        .map(|budget| budget.measures())
        .collect()
}

fn walked(
    text: &Text,
    meter: Option<&Rc<Meter>>,
    tally: Tally,
) -> (ir::Program, Vec<Rc<Budget>>, Tally) {
    let sentences = text.sentences.len();
    let mut walker = Walker {
        text,
        toks: text.sentences.iter().map(|s| lex(&s.body)).collect(),
        tally,
        before: BTreeMap::new(),
        budgets: (0..sentences)
            .map(|_| {
                Rc::new(
                    meter.map_or_else(Budget::default, |meter| Budget::metered(Rc::clone(meter))),
                )
            })
            .collect(),
        reported: vec![false; sentences],
    };
    let program = read_program(&mut walker);
    (program, walker.budgets, walker.tally)
}

fn owners(steps: &[Step], tally: &mut Tally) {
    for step in steps {
        for child in &step.children {
            tally.owns(step.sentence, child.sentence);
        }
        owners(&step.children, tally);
    }
}

fn read_program(walker: &mut Walker<'_>) -> ir::Program {
    let text = walker.text;
    let mut top: Vec<(usize, Step)> = Vec::new();
    walker.next(Stage::Steps);
    for file in 0..text.files.len() {
        let sentences: Vec<&Sentence> = text
            .sentences
            .iter()
            .filter(|s| s.file_index == file)
            .collect();
        let built = build(&sentences);
        sentence_before(&built.steps, &mut walker.before);
        owners(&built.steps, &mut walker.tally);
        for refusal in built.refusals {
            walker.tally.push(refusal);
        }
        top.extend(built.steps.into_iter().map(|step| (file, step)));
    }
    walker.next(Stage::Placed);
    let mut definitions = Vec::new();
    let mut statements = Vec::new();
    for (file, step) in top {
        let id = step.sentence;
        if !walker.open(id) {
            continue;
        }
        match def_kind(&walker.toks[id]) {
            Some(kind) => {
                walker.refuse_owning_nothing(&step);
                definitions.push((kind, step));
            }
            None if file == MAIN_FILE => statements.push(step),
            None => {
                walker.refuse(
                    GCode::G0007,
                    id,
                    "this file holds only definitions, so this statement cannot run here",
                );
            }
        }
    }
    let mut globals = Globals::default();
    let mut program = ir::Program::default();
    walker.next(Stage::Kinds);
    walker.kinds(&definitions, &mut globals);
    program.kind_words = globals.kind_words();
    walker.next(Stage::Shapes);
    walker.shapes(&definitions, &mut globals, &mut program);
    walker.next(Stage::Heads);
    walker.heads(&definitions, &mut globals, &mut program);
    walker.next(Stage::Bodies);
    walker.bodies(&definitions, &globals, &mut program);
    walker.next(Stage::Statements);
    let mut ctx = Ctx {
        globals: &globals,
        locals: Vec::new(),
        area: Area::Main,
    };
    program.main = walker.list(&statements, &mut ctx, Spot::Sentence);
    walker.check_lists(&program.main);
    walker.renames_beside_own_procedure(&program.main, &globals);
    walker.next(Stage::Statements);
    program
}

impl<'t> Walker<'t> {
    fn kinds(&mut self, definitions: &[(DefKind, Step)], globals: &mut Globals) {
        for (kind, step) in definitions {
            if !matches!(kind, DefKind::Choice | DefKind::Record) || !self.open(step.sentence) {
                continue;
            }
            let toks = &self.toks[step.sentence];
            let end = head_end(toks);
            match kind_head(&toks[1..end]) {
                Err(code) => self.refuse(code, step.sentence, "this kind cannot be named so: a kind's name is plain words, none of them a reserved word, a number or a limit word"),
                Ok(head) => {
                    let plural_taken = head.words.as_ref().is_some_and(|w| {
                        globals
                            .kind_plurals
                            .contains_key(&crate::scope::word_key(&crate::names::plural(w)))
                    });
                    if globals.kinds.contains_key(&head.key) || plural_taken {
                        self.refuse(GCode::G0006, step.sentence, "this kind is already defined");
                    } else {
                        globals.add_kind(&head.key, head.words.as_deref(), &head.strict);
                    }
                }
            }
        }
    }

    fn shapes(
        &mut self,
        definitions: &[(DefKind, Step)],
        globals: &mut Globals,
        program: &mut ir::Program,
    ) {
        for (kind, step) in definitions {
            if !matches!(kind, DefKind::Choice | DefKind::Record) || !self.open(step.sentence) {
                continue;
            }
            let toks = self.toks[step.sentence].clone();
            let end = head_end(&toks);
            let Ok(head) = kind_head(&toks[1..end]) else {
                continue;
            };
            let snapshot = globals.clone();
            let ctx = adjective_ctx(&snapshot);
            let r = self.reader(step.sentence, &toks, &ctx);
            if self.overran(step.sentence) {
                continue;
            }
            match kind {
                DefKind::Choice => match choice(&r, &head, step.sentence) {
                    Err(code) => self.refuse(code, step.sentence, "these options cannot be read: each option is a plain name, with what it holds in brackets"),
                    Ok((choice, defs)) => {
                        let mut made = globals.clone();
                        let mut clashes = Vec::new();
                        for (key, def) in defs {
                            let quoted = quoted_key(&format!("{}.{}", def.kind, def.option));
                            made.quoted_options.insert(quoted, def.clone());
                            if let Some(key) = key {
                                if owned_names(&made)(&key) {
                                    clashes.push(key.clone());
                                }
                                made.options.entry(key).or_default().push(def);
                            }
                        }
                        for key in &clashes {
                            self.refuse(
                                GCode::G0006,
                                step.sentence,
                                format!("{key} already names something, so it cannot name this too"),
                            );
                        }
                        if clashes.is_empty() {
                            *globals = made;
                            program.choices.push(choice);
                        }
                    }
                },
                _ => match record(&r, &head, step.sentence) {
                    Err(fault) => self.refuse(fault.code, step.sentence, fault.message),
                    Ok(record) => {
                        for (field, _) in &record.fields {
                            globals
                                .fields
                                .insert(field.replace('_', " "), field.clone());
                        }
                        globals.records.insert(
                            record.name.clone(),
                            record.fields.iter().map(|f| f.0.clone()).collect(),
                        );
                        program.records.push(record);
                    }
                },
            }
        }
    }

    fn heads(
        &mut self,
        definitions: &[(DefKind, Step)],
        globals: &mut Globals,
        program: &mut ir::Program,
    ) {
        for (kind, step) in definitions {
            let id = step.sentence;
            if !self.open(id) {
                continue;
            }
            if self.tally.uses_withheld(id) {
                self.tally.withhold(id);
                continue;
            }
            let toks = self.toks[id].clone();
            let snapshot = globals.clone();
            let ctx = adjective_ctx(&snapshot);
            let r = self.reader(id, &toks, &ctx);
            if self.overran(id) {
                continue;
            }
            match kind {
                DefKind::Constant => match constant(&r, id) {
                    Err(code) => self.refuse(
                        code,
                        id,
                        "a constant is one term: a number, a decimal, a text, true or false",
                    ),
                    Ok((key, mut strict, mut value)) => {
                        if !key.starts_with('\'') && globals.kinds.values().any(|k| *k == strict) {
                            strict.push('_');
                            value.name.clone_from(&strict);
                        }
                        if owned_names(globals)(&key)
                            || globals.constants.values().any(|c| *c == strict)
                            || globals.kinds.values().any(|k| *k == strict)
                        {
                            self.refuse(GCode::G0006, id, "this name is already defined");
                        } else {
                            globals.constants.insert(key, strict);
                            program.constants.push(value);
                        }
                    }
                },
                DefKind::Adjective => match adjective_head(&r) {
                    Err(fault) => self.refuse(fault.code, id, fault.message),
                    Ok((_, key, strict, _)) => {
                        if owned_names(globals)(&key) {
                            self.refuse(GCode::G0006, id, "this name is already defined");
                        } else {
                            globals.adjectives.insert(key, strict);
                        }
                    }
                },
                DefKind::Procedure => match procedure_head(&r) {
                    Err(fault) => self.refuse(fault.code, id, fault.message),
                    Ok(head) => {
                        if !self.sentence(id).colon {
                            self.refuse(
                                GCode::G0007,
                                id,
                                "a procedure's head ends with a colon, and its numbered steps follow it",
                            );
                            continue;
                        }
                        if owned_names(globals)(&head.key)
                            || globals.procs.values().any(|p| p.strict == head.strict)
                        {
                            self.refuse(GCode::G0006, id, "this name is already defined");
                        } else {
                            globals.procs.insert(head.key.clone(), proc_info(&head));
                            program.procedures.push(ir::Procedure {
                                sentence: id,
                                name: head.strict,
                                params: head.params,
                                giving: head.giving,
                                body: Vec::new(),
                            });
                        }
                    }
                },
                DefKind::Program => {
                    let n = toks.len();
                    match r.kind(4, n) {
                        Some(kind) if program.gives_back.is_none() => {
                            program.gives_back = Some((id, kind))
                        }
                        Some(_) => self.refuse(
                            GCode::G0006,
                            id,
                            "the program's result is already given in an earlier sentence",
                        ),
                        None => {
                            let words = crate::defs::words_of(&toks[4..n]);
                            self.refuse(GCode::G0003, id, crate::defs::not_a_kind(&words));
                        }
                    }
                }
                DefKind::Choice | DefKind::Record => {}
            }
        }
    }

    fn bodies(
        &mut self,
        definitions: &[(DefKind, Step)],
        globals: &Globals,
        program: &mut ir::Program,
    ) {
        for (kind, step) in definitions {
            if !self.open(step.sentence) {
                continue;
            }
            match kind {
                DefKind::Adjective => self.adjective_body(step.sentence, globals, program),
                DefKind::Procedure => self.procedure_body(step, globals, program),
                _ => {}
            }
        }
        self.drop_withheld(program);
    }

    fn adjective_body(&mut self, id: usize, globals: &Globals, program: &mut ir::Program) {
        if self.tally.uses_withheld(id) {
            self.tally.withhold(id);
            return;
        }
        let toks = self.toks[id].clone();
        let ctx = adjective_ctx(globals);
        let r = self.reader(id, &toks, &ctx);
        let Ok((kind, _, strict, when)) = adjective_head(&r) else {
            return;
        };
        let conds = program_names_first(|| r.cond(when + 1, toks.len()), |conds| !conds.is_empty());
        if self.overran(id) {
            return;
        }
        if r.overflowed() && !conds.is_empty() {
            self.refuse(GCode::G0002, id, MORE_THAN_ONE_MEANING);
            return;
        }
        match conds.len() {
            0 => {
                let fault = crate::diagnose::cond_failure(&r, when + 1, toks.len());
                self.tally.push(fault.refused_at(self.sentence(id)));
                return;
            }
            1 => {}
            _ => {
                let said = self.stretch(id).readings_said(
                    &conds,
                    |cond| every_cond(Vec::new(), vec![cond]),
                    |again, budget| {
                        let r = Reader::sharing(again, &ctx, budget, 0);
                        let Ok((_, _, _, when)) = adjective_head(&r) else {
                            return Vec::new();
                        };
                        r.cond(when + 1, again.len())
                    },
                );
                self.refuse_meanings(id, MORE_THAN_ONE_MEANING, said);
                return;
            }
        }
        if let Some(what) = outside_adjective(&conds[0]) {
            self.refuse(
                GCode::G0005,
                id,
                format!("an adjective's condition may use only it, constants, options and other adjectives, not {what}"),
            );
            return;
        }
        program.adjectives.push(ir::Adjective {
            sentence: id,
            name: strict,
            kind,
            cond: conds[0].clone(),
        });
    }

    fn drop_withheld(&mut self, program: &mut ir::Program) {
        loop {
            let before = self.tally.closed_count();
            let tally = &mut self.tally;
            program.adjectives.retain(|adjective| {
                let kept = !tally.uses_withheld(adjective.sentence);
                if !kept {
                    tally.withhold(adjective.sentence);
                }
                kept
            });
            for procedure in &mut program.procedures {
                drop_withheld_nodes(&mut procedure.body, tally);
            }
            if self.tally.closed_count() == before {
                return;
            }
        }
    }

    fn procedure_body(&mut self, step: &Step, globals: &Globals, program: &mut ir::Program) {
        let id = step.sentence;
        let mut ctx = Ctx {
            globals,
            locals: Vec::new(),
            area: Area::Procedure,
        };
        let Some(index) = program.procedures.iter().position(|p| p.sentence == id) else {
            return;
        };
        for param in &program.procedures[index].params {
            if !param.quoted {
                self.check_local(id, &param.name, &ctx);
            }
            ctx = ctx.with_local_at(
                Bound {
                    strict: param.name.clone(),
                    quoted: param.quoted,
                },
                id,
            );
        }
        let body = self.list(&step.children, &mut ctx, Spot::Step);
        self.no_arguments(&body);
        self.check_lists(&body);
        self.renames_beside_own_procedure(&body, globals);
        program.procedures[index].body = body;
    }

    fn no_arguments(&mut self, nodes: &[Node]) {
        for node in nodes {
            let mut found: Vec<usize> = Vec::new();
            visit_vals_by_sentence(node, &mut |sentence, v| {
                if matches!(v, Val::Arguments) && !found.contains(&sentence) {
                    found.push(sentence);
                }
            });
            for sentence in found {
                self.refuse(
                    GCode::G0007,
                    sentence,
                    "the arguments can be used only in the program's own statements",
                );
            }
            for_each_body(&node.stmt, &mut |body| self.no_arguments(body));
        }
    }

    fn renames_beside_own_procedure(&mut self, nodes: &[Node], globals: &Globals) {
        let own = globals
            .procs
            .iter()
            .find(|(_, info)| info.strict == RENAME_FILE)
            .map(|(key, _)| key.clone());
        if let Some(own) = own {
            self.no_renames(nodes, &own);
        }
    }

    fn no_renames(&mut self, nodes: &[Node], own: &str) {
        for node in nodes {
            let mut found: Vec<usize> = Vec::new();
            if matches!(node.stmt, Stmt::RenameFile { .. }) {
                found.push(node.sentence);
            }
            visit_vals_by_sentence(node, &mut |sentence, v| {
                if matches!(v, Val::OutcomeOfRenaming(..)) && !found.contains(&sentence) {
                    found.push(sentence);
                }
            });
            for sentence in found {
                self.refuse(
                    GCode::G0006,
                    sentence,
                    format!("this program's procedure {own} has the name the rename sentence needs, so the sentence would call that procedure"),
                );
            }
            for_each_body(&node.stmt, &mut |body| self.no_renames(body, own));
        }
    }

    fn list(&mut self, steps: &[Step], ctx: &mut Ctx<'_>, spot: Spot) -> Vec<Node> {
        let mut out: Vec<Node> = Vec::new();
        for step in steps {
            let id = step.sentence;
            if !self.open(id) {
                self.bind_withheld(id, ctx);
                continue;
            }
            if self.belongs_to_a_refused_if(id) {
                self.tally.withhold(id);
                continue;
            }
            let toks = self.toks[id].clone();
            if spot != Spot::Sentence && def_kind(&toks).is_some() {
                self.refuse(
                    GCode::G0007,
                    id,
                    "a definition is never a numbered step, and this one is written as a step",
                );
                continue;
            }
            let colon = self.sentence(id).colon;
            let parts = pieces(&self.reader(id, &toks, ctx), colon);
            if self.overran(id) {
                continue;
            }
            let budget = Rc::clone(&self.budgets[id]);
            for (index, &(a, b)) in parts.iter().enumerate() {
                let piece = Piece {
                    id,
                    part: (index, parts.len()),
                    toks: &toks[a..b],
                    step,
                    list_spot: spot,
                    spot: piece_spot(index, parts.len(), spot),
                };
                let readings = program_names_first(
                    || {
                        let r = Reader::sharing(piece.toks, ctx, Rc::clone(&budget), a);
                        Readings::of(&Forms::of(r, id, colon, piece.spot))
                    },
                    Readings::reads,
                );
                if self.overran(id) {
                    break;
                }
                self.place_reading(piece, readings, ctx, &mut out);
            }
        }
        out
    }

    fn bind_withheld(&self, id: usize, ctx: &mut Ctx<'_>) {
        let bound = match self.tally.local_made(id).and_then(name_tokens) {
            Some(NameToks::Words(words)) => Bound {
                strict: lower_name(&words),
                quoted: false,
            },
            Some(NameToks::Quoted(strict)) => Bound {
                strict,
                quoted: true,
            },
            None => return,
        };
        *ctx = ctx.with_local_at(bound, id);
    }

    fn belongs_to_a_refused_if(&self, id: usize) -> bool {
        let starts = |at: usize, word: &str| self.toks[at].first().is_some_and(|t| t.is(word));
        starts(id, "otherwise")
            && self.before.get(&id).is_some_and(|&before| {
                self.tally.closed(before) && (starts(before, "if") || starts(before, "otherwise"))
            })
    }

    fn record_locals(&mut self, id: usize, stmt: &Stmt, ctx: &Ctx<'_>) {
        let node = Node {
            sentence: id,
            stmt: stmt.clone(),
        };
        let mut makers = Vec::new();
        visit_vals_by_sentence(&node, &mut |_, value| {
            if let Val::Local(name) = value
                && let Some(maker) = ctx.maker_of(name)
                && !makers.contains(&maker)
            {
                makers.push(maker);
            }
        });
        self.tally.uses_locals(id, makers);
    }

    fn place_reading(
        &mut self,
        piece: Piece<'_>,
        found: Readings,
        ctx: &mut Ctx<'_>,
        out: &mut Vec<Node>,
    ) {
        let Piece {
            id,
            part,
            toks,
            step,
            list_spot,
            spot,
        } = piece;
        let readings = found.all;
        let colon = self.sentence(id).colon;
        let count = readings.len();
        if found.too_many && count > 0 {
            self.refuse(GCode::G0002, id, MORE_THAN_ONE_MEANING);
            self.bind_withheld(id, ctx);
            return;
        }
        let reading = match count {
            0 => {
                let refusal = failure(toks, ctx, self.sentence(id), colon, spot);
                self.tally.push(refusal);
                self.bind_withheld(id, ctx);
                return;
            }
            1 => readings.into_iter().next(),
            _ => {
                let otherwise = readings.iter().all(|r| matches!(r, Reading::Otherwise(_)));
                if otherwise && self.open_if(id, out).is_none() {
                    self.refuse_unattached(id, part.0);
                }
                let said =
                    self.stretch(id)
                        .readings_said(&readings, conds_of_reading, |again, budget| {
                            let whole = Reader::sharing(again, ctx, Rc::clone(&budget), 0);
                            let parts = pieces(&whole, colon);
                            if parts.len() != part.1 {
                                return Vec::new();
                            }
                            let mut found = Vec::new();
                            for (index, &(a, b)) in parts.iter().enumerate() {
                                let r = Reader::sharing(&again[a..b], ctx, Rc::clone(&budget), a);
                                let spot = piece_spot(index, parts.len(), list_spot);
                                let all = Forms::of(r, id, colon, spot).readings();
                                if index == part.0 {
                                    found = all;
                                } else if all.len() != 1 {
                                    return Vec::new();
                                }
                            }
                            found
                        });
                self.refuse_meanings(id, MORE_THAN_ONE_MEANING, said);
                self.bind_withheld(id, ctx);
                return;
            }
        };
        let Some(reading) = reading else { return };
        if let Reading::Stmt(stmt) | Reading::Otherwise(Some(stmt)) = &reading {
            self.record_locals(id, stmt, ctx);
        }
        if self.tally.uses_withheld(id) {
            self.tally.withhold(id);
            self.bind_withheld(id, ctx);
            return;
        }
        match reading {
            Reading::Stmt(stmt) => {
                if has_inline_depending(&stmt) {
                    self.refuse(
                        GCode::G0007,
                        id,
                        "Depending on is never the part after a comma",
                    );
                    self.bind_withheld(id, ctx);
                    return;
                }
                let mut bound = Vec::new();
                bound_in_sentence(&stmt, id, &mut bound);
                for name in bound.iter().filter(|name| !name.quoted) {
                    self.check_local(id, &name.strict, ctx);
                }
                let introduced = introduced(&stmt);
                if let Some(made) = introduced.as_ref().filter(|made| !made.quoted) {
                    self.check_local(id, &made.strict, ctx);
                }
                if self.tally.closed(id) {
                    self.bind_withheld(id, ctx);
                    return;
                }
                let stmt = self.fill(stmt, step, ctx, colon, id);
                out.push(Node { sentence: id, stmt });
                if let Some(bound) = introduced {
                    *ctx = ctx.with_local_at(bound, id);
                }
            }
            Reading::Otherwise(body) => self.attach_otherwise(id, part.0, body, step, ctx, out),
            Reading::Case(..) | Reading::OtherwiseCase(..) => {
                self.refuse(
                    GCode::G0007,
                    id,
                    "a case belongs to a depending on, and this one is not a step of one",
                );
            }
        }
    }

    fn check_local(&mut self, id: usize, strict: &str, ctx: &Ctx<'_>) {
        let key = crate::names::spoken_key(strict);
        let globals = ctx.globals;
        if globals.constants.contains_key(&key)
            || globals.adjectives.contains_key(&key)
            || globals.options.contains_key(&key)
        {
            self.refuse(
                GCode::G0006,
                id,
                format!("{key} already names a constant, an option or an adjective, so it cannot name this too"),
            );
        }
    }

    fn fill(&mut self, stmt: Stmt, step: &Step, ctx: &Ctx<'_>, colon: bool, id: usize) -> Stmt {
        if !colon {
            return stmt;
        }
        let mut inner = ctx.clone();
        match stmt {
            Stmt::If {
                mut arms,
                otherwise,
            } => {
                if let Some(arm) = arms.last_mut() {
                    arm.body = self.owned(step, &mut inner);
                }
                Stmt::If { arms, otherwise }
            }
            Stmt::ForEach { item, list, .. } => {
                let mut inner = inner.with_local_at(item.clone(), id);
                let body = self.owned(step, &mut inner);
                Stmt::ForEach { item, list, body }
            }
            Stmt::Count {
                counter, from, to, ..
            } => {
                let mut inner = inner.with_local_at(counter.clone(), id);
                let body = self.owned(step, &mut inner);
                Stmt::Count {
                    counter,
                    from,
                    to,
                    body,
                }
            }
            Stmt::While { cond, .. } => {
                let body = self.owned(step, &mut inner);
                Stmt::While { cond, body }
            }
            Stmt::Depending { value, .. } => {
                self.refuse_owning_nothing(step);
                let cases = self.cases(&step.children, ctx);
                Stmt::Depending { value, cases }
            }
            other => {
                self.refuse_colon(id);
                other
            }
        }
    }

    fn cases(&mut self, steps: &[Step], ctx: &Ctx<'_>) -> Vec<Case> {
        let mut out = Vec::new();
        for step in steps {
            let id = step.sentence;
            if !self.open(id) {
                continue;
            }
            let toks = self.toks[id].clone();
            let colon = self.sentence(id).colon;
            let budget = Rc::clone(&self.budgets[id]);
            let found = program_names_first(
                || {
                    let r = Reader::sharing(&toks, ctx, Rc::clone(&budget), 0);
                    case_readings(&Forms::of(r, id, colon, Spot::Case))
                },
                Readings::reads,
            );
            if self.overran(id) {
                continue;
            }
            let cases = found.all;
            if found.too_many && !cases.is_empty() {
                self.refuse(GCode::G0002, id, CASE_WITH_MORE_THAN_ONE_MEANING);
                continue;
            }
            match cases.len() {
                0 => {
                    let mut refusal = failure(&toks, ctx, self.sentence(id), colon, Spot::Case);
                    if def_kind(&toks).is_some() {
                        refusal = Refusal::at_sentence(
                            GCode::G0007,
                            self.sentence(id),
                            "a definition is never a numbered step, and this one is written as a step",
                        );
                    }
                    self.tally.push(refusal);
                }
                1 => {
                    let (pattern, body) = match cases.into_iter().next() {
                        Some(Reading::Case(pattern, body)) => (pattern, body),
                        Some(Reading::OtherwiseCase(body)) => (Pat::Anything, body),
                        _ => continue,
                    };
                    for bind in pattern_binds(&pattern).iter().filter(|b| !b.quoted) {
                        self.check_local(id, &bind.strict, ctx);
                    }
                    let body = match body {
                        Some(stmt) => vec![Node { sentence: id, stmt }],
                        None if colon => {
                            let mut inner = ctx.clone();
                            for bind in pattern_binds(&pattern) {
                                inner = inner.with_local_at(bind, id);
                            }
                            self.owned(step, &mut inner)
                        }
                        None => Vec::new(),
                    };
                    out.push(Case {
                        sentence: id,
                        pattern,
                        body,
                    });
                }
                _ => {
                    let said = self.stretch(id).readings_said(
                        &cases,
                        conds_of_reading,
                        |again, budget| {
                            let r = Reader::sharing(again, ctx, budget, 0);
                            case_readings(&Forms::of(r, id, colon, Spot::Case)).all
                        },
                    );
                    self.refuse_meanings(id, CASE_WITH_MORE_THAN_ONE_MEANING, said);
                }
            }
        }
        out
    }

    fn refuse_unattached(&mut self, id: usize, piece: usize) {
        let before = match piece {
            0 => self.before.get(&id).copied(),
            _ => Some(id),
        };
        let its_if_refused = before.is_some_and(|if_id| {
            self.tally.closed(if_id)
                && self.toks[if_id]
                    .first()
                    .is_some_and(|first| first.is("if") || first.is("otherwise"))
        });
        if its_if_refused {
            self.tally.withhold(id);
        } else {
            self.refuse(GCode::G0007, id, OTHERWISE_WITHOUT_ITS_IF);
        }
    }

    fn attach_otherwise(
        &mut self,
        id: usize,
        piece: usize,
        body: Option<Stmt>,
        step: &Step,
        ctx: &Ctx<'_>,
        out: &mut [Node],
    ) {
        if self.open_if(id, out).is_none() {
            self.refuse_unattached(id, piece);
            return;
        }
        let Some(Node {
            stmt: Stmt::If {
                arms,
                otherwise: None,
            },
            ..
        }) = out.last_mut()
        else {
            return;
        };
        let colon = self.sentence(id).colon;
        match body {
            Some(Stmt::If {
                arms: more,
                otherwise,
            }) => {
                let mut more = more;
                if colon {
                    let mut inner = ctx.clone();
                    if let Some(arm) = more.last_mut() {
                        arm.body = self.owned(step, &mut inner);
                    }
                }
                for arm in &mut more {
                    arm.sentence = id;
                }
                arms.extend(more);
                if let Some(otherwise) = otherwise
                    && let Some(Node {
                        stmt:
                            Stmt::If {
                                otherwise: slot, ..
                            },
                        ..
                    }) = out.last_mut()
                {
                    *slot = Some(otherwise);
                }
            }
            Some(stmt) => {
                let node = Node { sentence: id, stmt };
                if let Some(Node {
                    stmt:
                        Stmt::If {
                            otherwise: slot, ..
                        },
                    ..
                }) = out.last_mut()
                {
                    *slot = Some((id, vec![node]));
                }
            }
            None => {
                let mut inner = ctx.clone();
                let body = self.owned(step, &mut inner);
                if let Some(Node {
                    stmt:
                        Stmt::If {
                            otherwise: slot, ..
                        },
                    ..
                }) = out.last_mut()
                {
                    *slot = Some((id, body));
                }
            }
        }
    }

    fn open_if<'n>(&self, id: usize, out: &'n [Node]) -> Option<&'n Node> {
        let last = out.last()?;
        let Stmt::If {
            arms,
            otherwise: None,
        } = &last.stmt
        else {
            return None;
        };
        let said_last = arms.last().map_or(last.sentence, |arm| arm.sentence);
        let follows = said_last == id || self.before.get(&id) == Some(&said_last);
        let same_chapter = in_one_chapter(self.sentence(said_last), self.sentence(id));
        (follows && same_chapter).then_some(last)
    }

    fn owned(&mut self, step: &Step, inner: &mut Ctx<'_>) -> Vec<Node> {
        self.refuse_owning_nothing(step);
        self.list(&step.children, inner, Spot::Step)
    }

    fn check_lists(&mut self, body: &[Node]) {
        let mut lists: Vec<&[Node]> = vec![body];
        while let Some(list) = lists.pop() {
            if list.len() > 1 {
                for node in list {
                    if matches!(node.stmt, Stmt::DoNothing) {
                        self.refuse(
                            GCode::G0007,
                            node.sentence,
                            "Do nothing is only a whole body, and here it stands beside other statements",
                        );
                    }
                }
            }
            for node in list {
                for_each_body(&node.stmt, &mut |body| lists.push(body));
            }
        }
    }
}

fn drop_withheld_nodes(nodes: &mut Vec<Node>, tally: &mut Tally) {
    nodes.retain(|node| {
        let mut sentences = vec![node.sentence];
        for_each_branch(&node.stmt, &mut |sentence, _| sentences.extend(sentence));
        let kept = !sentences.iter().any(|&id| tally.uses_withheld(id));
        if !kept {
            for id in sentences {
                tally.withhold(id);
            }
        }
        kept
    });
    for node in nodes {
        for body in bodies_mut(&mut node.stmt) {
            drop_withheld_nodes(body, tally);
        }
    }
}

fn bodies_mut(stmt: &mut Stmt) -> Vec<&mut Vec<Node>> {
    match stmt {
        Stmt::If { arms, otherwise } => arms
            .iter_mut()
            .map(|arm| &mut arm.body)
            .chain(otherwise.as_mut().map(|(_, body)| body))
            .collect(),
        Stmt::ForEach { body, .. } | Stmt::Count { body, .. } | Stmt::While { body, .. } => {
            vec![body]
        }
        Stmt::Depending { cases, .. } => cases.iter_mut().map(|case| &mut case.body).collect(),
        _ => Vec::new(),
    }
}

pub fn pattern_binds(pattern: &Pat) -> Vec<Bound> {
    match pattern {
        Pat::Option { binds, .. } => binds.iter().flatten().cloned().collect(),
        Pat::Some(Some(b)) | Pat::Success(Some(b)) | Pat::Failure(Some(b)) => vec![b.clone()],
        _ => Vec::new(),
    }
}

fn has_inline_depending(stmt: &Stmt) -> bool {
    let inline = |body: &[Node]| {
        body.iter()
            .any(|n| matches!(n.stmt, Stmt::Depending { .. }) || has_inline_depending(&n.stmt))
    };
    match stmt {
        Stmt::If { arms, otherwise } => {
            arms.iter().any(|a| inline(&a.body))
                || otherwise.as_ref().is_some_and(|(_, b)| inline(b))
        }
        Stmt::ForEach { body, .. } | Stmt::Count { body, .. } | Stmt::While { body, .. } => {
            inline(body)
        }
        _ => false,
    }
}

fn bound_in_sentence(stmt: &Stmt, id: usize, out: &mut Vec<Bound>) {
    match stmt {
        Stmt::ForEach { item, .. } => out.push(item.clone()),
        Stmt::Count { counter, .. } => out.push(counter.clone()),
        _ => {}
    }
    for_each_body(stmt, &mut |body| {
        for node in body.iter().filter(|node| node.sentence == id) {
            out.extend(introduced(&node.stmt));
            bound_in_sentence(&node.stmt, id, out);
        }
    });
}

fn introduced(stmt: &Stmt) -> Option<Bound> {
    match stmt {
        Stmt::Let { name, .. }
        | Stmt::NumberOr { name, .. }
        | Stmt::Ask { name, .. }
        | Stmt::ReadLine { name }
        | Stmt::ReadRest { name }
        | Stmt::ReadFile { name, .. } => Some(name.clone()),
        _ => None,
    }
}

pub fn for_each_body<'n>(stmt: &'n Stmt, visit: &mut dyn FnMut(&'n [Node])) {
    for_each_branch(stmt, &mut |_, body| visit(body));
}

pub fn for_each_branch<'n>(stmt: &'n Stmt, visit: &mut dyn FnMut(Option<usize>, &'n [Node])) {
    match stmt {
        Stmt::If { arms, otherwise } => {
            for Arm { sentence, body, .. } in arms {
                visit(Some(*sentence), body);
            }
            if let Some((sentence, body)) = otherwise {
                visit(Some(*sentence), body);
            }
        }
        Stmt::ForEach { body, .. } | Stmt::Count { body, .. } | Stmt::While { body, .. } => {
            visit(None, body)
        }
        Stmt::Depending { cases, .. } => {
            for case in cases {
                visit(Some(case.sentence), &case.body);
            }
        }
        _ => {}
    }
}

pub fn visit_vals(stmt: &Stmt, visit: &mut dyn FnMut(&Val)) {
    let (vals, conds) = crate::walk::stmt_parts(stmt);
    visit_inside(vals, conds, visit);
}

pub fn visit_vals_by_sentence(node: &Node, visit: &mut dyn FnMut(usize, &Val)) {
    match &node.stmt {
        Stmt::If { arms, .. } => {
            for arm in arms {
                visit_inside(Vec::new(), vec![&arm.cond], &mut |v| visit(arm.sentence, v));
            }
        }
        stmt => visit_vals(stmt, &mut |v| visit(node.sentence, v)),
    }
}

pub fn visit_inside<'v>(vals: Vec<&'v Val>, conds: Vec<&'v Cond>, visit: &mut dyn FnMut(&Val)) {
    visit_each_part(vals, conds, &mut |_| {}, visit);
}

fn visit_each_part<'v>(
    mut vals: Vec<&'v Val>,
    mut conds: Vec<&'v Cond>,
    on_cond: &mut dyn FnMut(&Cond),
    on_val: &mut dyn FnMut(&Val),
) {
    while !vals.is_empty() || !conds.is_empty() {
        if let Some(cond) = conds.pop() {
            on_cond(cond);
            crate::walk::cond_children(cond, &mut vals, &mut conds);
        }
        if let Some(val) = vals.pop() {
            on_val(val);
            crate::walk::children(val, &mut vals, &mut conds);
        }
    }
}

const OTHERWISE_WITHOUT_ITS_IF: &str = "an Otherwise must follow an if that has no Otherwise yet, in the same chapter at the same step level";

fn outside_adjective(cond: &Cond) -> Option<&'static str> {
    let found = Cell::new(None);
    let note = |used: Use| found.set(found.get().or_else(|| not_in_an_adjective(used)));
    visit_each_part(
        Vec::new(),
        vec![cond],
        &mut |cond| {
            if let Cond::Adjective(..) = cond {
                note(Use::Adjective);
            }
        },
        &mut |val| note(use_of(val)),
    );
    found.get()
}

fn use_of(val: &Val) -> Use {
    match val {
        Val::It => Use::It,
        Val::Constant(_) => Use::Constant,
        Val::Option { .. } => Use::Option,
        Val::Local(_) => Use::Local,
        Val::ResultOf(..) | Val::StoppingResultOf(..) | Val::OutcomeOf(..) => Use::Procedure,
        Val::Arguments => Use::Arguments,
        Val::NextLine | Val::RestOfInput => Use::Input,
        Val::Contents(_) => Use::FileContents,
        Val::OutcomeOfWriting(..) | Val::OutcomeOfSaying { .. } => Use::Writing,
        Val::OutcomeOfRenaming(..) => Use::Renaming,
        _ => Use::Phrase,
    }
}
