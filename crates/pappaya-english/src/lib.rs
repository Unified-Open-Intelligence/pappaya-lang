#[cfg(test)]
mod adjective_forms;
mod adjectives;
mod brackets;
mod case_folding;
mod defs;
mod diagnose;
mod divisions;
mod explain;
mod fix;
mod folder;
mod forms;
mod ir;
mod legacy;
mod lex;
mod map;
mod names;
#[cfg(test)]
mod near_form_cases;
mod near_forms;
mod origins;
mod program;
mod reader;
mod readings;
mod refusal;
mod same;
pub mod sayback;
mod scope;
mod tally;
mod text;
mod tree;
mod ty;
mod walk;

use std::collections::BTreeMap;
use std::rc::Rc;

use pappaya_check::resolved;
use pappaya_diag::{Code, Diagnostic, Span};
use pappaya_syntax::ast::Item;
use pappaya_syntax::{ast, parse, render, respanned, shape, spans_of};

pub use case_folding::{CASE_FOLDING, CASE_FOLDING_VERSION, fold};
pub use explain::{core_message_patterns, explained_by};
pub use fix::MOST_FIX_STEPS;
use fix::Meter;
pub use folder::{FolderProblem, MAIN_FILE, english_file_names, english_files_in};
#[cfg(feature = "test-names")]
pub use names::{Readings, Synonym, with_synonyms};
pub use origins::{Origins, Said};
#[cfg(feature = "test-measures")]
pub use reader::Measures;
pub use reader::{MOST_OPERATORS, MOST_READING_STEPS, MOST_READINGS};
pub use refusal::{Blamed, GCode, Kind, Refusal, TokenAt, Where};
pub use same::{canonical, same_program};
use sayback::Words;
pub use sayback::{SaidFile, say_back};
pub use tally::{MOST_REFUSALS, READING_STOPPED, Refused};
use tally::{Stage, Tally};
pub use text::{Place, SourceFile, same_title, title_key};
use ty::Ty;

pub const ENGLISH_EXTENSION: &str = "pap";

pub struct Checked {
    mapped: ast::Program,
    resolved: resolved::Program,
    origins: Origins,
    text: text::Text,
}

pub struct StrictCode {
    pub text: String,
    pub program: resolved::Program,
    pub origins: Origins,
}

impl Checked {
    pub fn matches_strict(&self, program: &ast::Program) -> bool {
        same_program(&self.mapped, program)
    }

    pub fn inputs(&self) -> &[resolved::Input] {
        self.resolved.inputs()
    }

    pub fn said_back(&self) -> Vec<SaidFile> {
        let divisions = divisions::kinds_of(&self.resolved);
        sayback::said_in_its_files(&self.mapped, &self.text, divisions)
    }

    pub fn in_strict_code(self) -> StrictCode {
        let text = render(&self.mapped);
        let parsed = parse(&text).expect("the strict code of a checked English program parses");
        assert!(
            shape(&parsed) == shape(&self.mapped),
            "the strict code of a checked English program reads back as another program"
        );
        let placed = spans_of(&parsed);
        let program = self.resolved.respanned(|span| placed_at(&placed, span));
        StrictCode {
            text,
            program,
            origins: self.origins,
        }
    }
}

pub(crate) fn numbered(program: &ast::Program) -> ast::Program {
    let mut count: u32 = 0;
    respanned(program, |span| {
        count = count
            .checked_add(1)
            .expect("a program has fewer than 2^32 spans");
        Span {
            node: count,
            ..span
        }
    })
}

fn placed_at(placed: &[Span], span: Span) -> Span {
    let Some(index) = span.node.checked_sub(1) else {
        return span;
    };
    usize::try_from(index)
        .ok()
        .and_then(|index| placed.get(index))
        .map(|place| Span {
            sentence: span.sentence,
            ..*place
        })
        .unwrap_or_else(|| {
            panic!(
                "a place in a checked English program names a node its strict code lacks: {span:?}"
            )
        })
}

pub fn read(files: &[SourceFile]) -> Result<ast::Program, Box<Refusal>> {
    let (text, headings) = text::split_all(files);
    read_result(read_text(files, text, headings, None))
}

#[cfg(feature = "test-measures")]
pub fn read_measuring_first(
    files: &[SourceFile],
) -> (Option<Measures>, Result<ast::Program, Box<Refusal>>) {
    let (text, headings) = text::split_all(files);
    let reading = read_text(files, text, headings, None);
    (reading.first_measures, read_result(reading))
}

fn read_result(reading: Reading) -> Result<ast::Program, Box<Refusal>> {
    match (reading.tally.refused(), reading.mapped) {
        (false, Some(mapped)) => Ok(mapped.program),
        _ => Err(refused(reading.tally).into_first()),
    }
}

pub fn check(files: &[SourceFile]) -> Result<Checked, Box<Refusal>> {
    check_with(files, pappaya_check::check)
}

pub fn check_with(
    files: &[SourceFile],
    core: impl FnOnce(&ast::Program) -> Result<resolved::Program, Vec<Diagnostic>>,
) -> Result<Checked, Box<Refusal>> {
    checked(files, core, None).map_err(|refused| first_fixed(files, refused, &Rc::default()))
}

pub fn check_all(files: &[SourceFile]) -> Result<Checked, Refused> {
    check_all_with(files, pappaya_check::check)
}

pub fn check_all_with(
    files: &[SourceFile],
    core: impl FnOnce(&ast::Program) -> Result<resolved::Program, Vec<Diagnostic>>,
) -> Result<Checked, Refused> {
    checked(files, core, None).map_err(|mut refused| {
        let meter = Rc::default();
        let seen = identities(&refused);
        for (index, refusal) in refused.refusals.iter_mut().enumerate() {
            with_fix(files, refusal, &others(&seen, index), &meter);
        }
        refused
    })
}

pub fn check_as_before_with(
    files: &[SourceFile],
    core: impl FnOnce(&ast::Program) -> Result<resolved::Program, Vec<Diagnostic>>,
) -> Result<Checked, Box<Refusal>> {
    legacy::as_before(|| checked(files, core, None)).map_err(Refused::into_first)
}

#[cfg(feature = "test-measures")]
pub fn fix_search(files: &[SourceFile]) -> (Option<Box<Refusal>>, usize) {
    let meter = Rc::default();
    let refused = checked(files, pappaya_check::check, None)
        .err()
        .map(|refused| first_fixed(files, refused, &meter));
    (refused, meter.taken())
}

fn refused(tally: Tally) -> Refused {
    tally
        .into_refused()
        .expect("a program the reader stops has a refusal")
}

type Identity = (String, String);

fn identities(refused: &Refused) -> Vec<Identity> {
    refused
        .refusals
        .iter()
        .map(|refusal| (refusal.heading(), refusal.message.clone()))
        .collect()
}

fn others(seen: &[Identity], index: usize) -> Vec<Identity> {
    let mut others: Vec<Identity> = seen
        .iter()
        .enumerate()
        .filter(|(at, _)| *at != index)
        .map(|(_, identity)| identity.clone())
        .collect();
    others.sort();
    others
}

fn first_fixed(files: &[SourceFile], refused: Refused, meter: &Rc<Meter>) -> Box<Refusal> {
    let left = others(&identities(&refused), 0);
    let mut first = refused.into_first();
    with_fix(files, &mut first, &left, meter);
    first
}

fn checked(
    files: &[SourceFile],
    core: impl FnOnce(&ast::Program) -> Result<resolved::Program, Vec<Diagnostic>>,
    meter: Option<&Rc<Meter>>,
) -> Result<Checked, Refused> {
    let (text, headings) = text::split_all(files);
    checked_text(files, text, headings, core, meter)
}

fn checked_text(
    files: &[SourceFile],
    text: text::Text,
    headings: Vec<Refusal>,
    core: impl FnOnce(&ast::Program) -> Result<resolved::Program, Vec<Diagnostic>>,
    meter: Option<&Rc<Meter>>,
) -> Result<Checked, Refused> {
    let reading = read_text(files, text, headings, meter);
    let (Some(map::Mapped { program, notes }), false) = (reading.mapped, reading.tally.refused())
    else {
        return Err(refused(reading.tally));
    };
    let text = reading.text;
    let mut tally = Tally::new(&text);
    tally.at(Stage::Core);
    match core(&numbered(&program)) {
        Ok(resolved) => {
            let unfit = divisions::unfit_notes(&text, &notes, &resolved);
            if unfit.is_empty() {
                return Ok(Checked {
                    mapped: program,
                    resolved,
                    origins: Origins::new(&text),
                    text,
                });
            }
            tally.push_all(unfit);
        }
        Err(diagnostics) => {
            let words = Words::new(&program);
            let refusals = diagnostics
                .iter()
                .map(|d| {
                    unkept_refusal(&text, &notes, d).unwrap_or_else(|| {
                        core_refusal(files, &text, &words, &with_written_sides(&notes, d))
                    })
                })
                .collect();
            tally.push_all(refusals);
        }
    }
    Err(tally
        .into_refused()
        .expect("the core refuses a program only with a diagnostic"))
}

fn with_fix(files: &[SourceFile], refusal: &mut Refusal, others: &[Identity], meter: &Rc<Meter>) {
    let Where::Sentence(place) = refusal.at.clone() else {
        return;
    };
    let mut candidates: Vec<(Option<String>, fix::Candidate)> =
        std::mem::take(&mut refusal.candidates)
            .into_iter()
            .map(|candidate| (None, candidate))
            .collect();
    if let Some(unknown) = refusal.unknown.take() {
        candidates.extend(
            unknown
                .near(meter)
                .map(|(name, candidate)| (Some(name), candidate)),
        );
    }
    let found = candidates.iter().find_map(|(asked, candidate)| {
        Some((asked, working(files, &place, others, candidate, meter)?))
    });
    if let Some((asked, fix)) = found {
        refusal.fixed(fix, asked.as_deref());
    }
}

fn working(
    files: &[SourceFile],
    place: &Place,
    others: &[Identity],
    candidate: &fix::Candidate,
    meter: &Rc<Meter>,
) -> Option<String> {
    let (mut text, headings) = text::split_all(files);
    let sentence = text.sentences.iter_mut().find(|s| s.place == *place)?;
    let id = sentence.id;
    let body = candidate.body(sentence)?;
    let said = fix::said(sentence, &body);
    sentence.rewritten(body);
    let Reading {
        mapped,
        text,
        tally,
        ..
    } = read_text(files, text, headings, Some(meter));
    let mapped = mapped?;
    if let Some(left) = tally.into_refused() {
        let mut seen = identities(&left);
        seen.sort();
        if left.stopped || left.closed.get(id).copied().unwrap_or(true) || seen != others {
            return None;
        }
    }
    let resolved = pappaya_check::check(&numbered(&mapped.program)).ok()?;
    divisions::unfit_notes(&text, &mapped.notes, &resolved)
        .is_empty()
        .then_some(said)
}

fn noted<'n>(notes: &'n [(u32, map::Note)], diagnostic: &Diagnostic) -> Vec<&'n map::Note> {
    notes
        .iter()
        .filter(|(origin, _)| *origin == diagnostic.span.origin)
        .map(|(_, note)| note)
        .collect()
}

fn with_written_sides(notes: &[(u32, map::Note)], diagnostic: &Diagnostic) -> Diagnostic {
    let mut diagnostic = diagnostic.clone();
    let Some((needs, _)) = diagnostic.message.split_once(", found ") else {
        return diagnostic;
    };
    let operator = diagnostic.code == Code::TypeMismatch && needs.starts_with('`');
    let sides: Vec<(&Ty, &Ty)> = noted(notes, &diagnostic)
        .into_iter()
        .filter_map(|note| match note {
            map::Note::Sides(left, right) => Some((left, right)),
            map::Note::Unkept(_) | map::Note::Divided { .. } => None,
        })
        .collect();
    let one = match sides.as_slice() {
        [(left, right)] if left.complete() && right.complete() => Some((*left, *right)),
        _ => None,
    };
    if let (true, Some((left, right))) = (operator, one) {
        diagnostic.message = format!(
            "{needs}, found {} and {}",
            left.strict_text(),
            right.strict_text()
        );
    }
    diagnostic
}

fn unkept_refusal(
    text: &text::Text,
    notes: &[(u32, map::Note)],
    diagnostic: &Diagnostic,
) -> Option<Refusal> {
    if diagnostic.code != Code::CannotInfer {
        return None;
    }
    let id = map::span_sentence(diagnostic.span)?;
    let message = noted(notes, diagnostic)
        .into_iter()
        .find_map(|note| match note {
            map::Note::Unkept(message) => Some(message),
            map::Note::Sides(..) | map::Note::Divided { .. } => None,
        })?;
    let sentence = text.sentences.get(id)?;
    Some(Refusal::at_sentence(GCode::G0003, sentence, message))
}

#[cfg(feature = "test-measures")]
pub fn values_mapped(files: &[SourceFile]) -> usize {
    let (text, headings) = text::split_all(files);
    read_text(files, text, headings, None).tally.mapped()
}

#[cfg(feature = "test-measures")]
pub fn measures(files: &[SourceFile]) -> Vec<Measures> {
    let (text, headings) = text::split_all(files);
    let mut tally = Tally::new(&text);
    for refusal in headings {
        tally.push(refusal);
    }
    program::measures(&text, tally)
}

struct Reading {
    #[cfg(feature = "test-measures")]
    first_measures: Option<Measures>,
    mapped: Option<map::Mapped>,
    text: text::Text,
    tally: Tally,
}

fn read_text(
    files: &[SourceFile],
    text: text::Text,
    headings: Vec<Refusal>,
    meter: Option<&Rc<Meter>>,
) -> Reading {
    let mut tally = Tally::new(&text);
    for refusal in headings {
        tally.push(refusal);
    }
    let walked = program::walk(&text, meter, tally);
    let mut tally = walked.tally;
    let mut mapped = None;
    if !tally.full() {
        tally.at(Stage::Values);
        mapped = map::map(&walked.program, &text, &mut tally);
    }
    if let Some(mapped) = &mapped {
        tally.at(Stage::Nesting);
        nesting(files, &text, mapped, &walked.levels, &mut tally);
    }
    if tally.refused() {
        tally.withhold_users();
    }
    Reading {
        #[cfg(feature = "test-measures")]
        first_measures: walked.first_measures,
        mapped,
        text,
        tally,
    }
}

fn nesting(
    files: &[SourceFile],
    text: &text::Text,
    mapped: &map::Mapped,
    levels: &[BTreeMap<usize, usize>],
    tally: &mut Tally,
) {
    let program = &mapped.program;
    let words = Words::new(program);
    let mut items: Vec<(usize, &Item)> = program
        .items
        .iter()
        .map(|item| (first_sentence(item).unwrap_or(usize::MAX), item))
        .collect();
    items.sort_by_key(|(first, _)| *first);
    for (first, item) in items {
        if tally.full() && tally.latest_kept().is_none_or(|latest| first > latest) {
            return;
        }
        let refused = match pappaya_syntax::check_nesting(item) {
            Err(d) => Some(
                too_deep_at(item, &d, levels, text)
                    .unwrap_or_else(|| core_refusal(files, text, &words, &d)),
            ),
            Ok(()) => brackets::written_brackets(item)
                .err()
                .map(|d| core_refusal(files, text, &words, &d)),
        };
        tally.push_all(refused.into_iter().collect());
    }
}

fn first_sentence(item: &Item) -> Option<usize> {
    let alone = ast::Program {
        items: vec![item.clone()],
    };
    spans_of(&alone)
        .into_iter()
        .filter_map(map::span_sentence)
        .min()
}

fn too_deep_at(
    item: &Item,
    diagnostic: &Diagnostic,
    levels: &[BTreeMap<usize, usize>],
    text: &text::Text,
) -> Option<Refusal> {
    let id = map::span_sentence(diagnostic.span)?;
    let sentence = text.sentences.get(id)?;
    let known = levels.get(id)?;
    let deepest = pappaya_syntax::levels(item)
        .into_iter()
        .filter(|(span, _)| map::span_sentence(*span) == Some(id))
        .map(|(_, level)| level)
        .max()?;
    let value = known.values().copied().max()?;
    let base = (deepest + 1).checked_sub(value)?;
    Some(reader::too_deep(sentence, known, base))
}

fn core_refusal(
    files: &[SourceFile],
    text: &text::Text,
    words: &Words,
    diagnostic: &Diagnostic,
) -> Refusal {
    let explained = explain::core(words, diagnostic.code, &diagnostic.message);
    let sentence = map::span_sentence(diagnostic.span)
        .and_then(|id| text.sentences.get(id))
        .or_else(|| text.sentences.last());
    match sentence {
        Some(sentence) => Refusal::core(diagnostic.code, sentence, explained),
        None => {
            let file = files.first().map(|f| f.name.clone()).unwrap_or_default();
            Refusal::core_at_start(diagnostic.code, file, explained)
        }
    }
}
