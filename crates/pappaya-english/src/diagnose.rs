use crate::fix::{self, Candidate, Edit, Unknown};
use crate::forms::{Forms, Spot, new_name};
use crate::legacy::worded_as_before;
use crate::lex::{OPENING_CURLY, Tok};
use crate::names::{is_builtin_type, is_limit, is_reserved, name_problem, spoken_key};
use crate::near_forms::{self, INCREASE, INCREASE_BY, SAID_AS_SAY};
use crate::program::colon_message;
use crate::reader::{Reader, note_in};
use crate::refusal::{Blamed, GCode, Refusal};
use crate::scope::{Area, Ctx};
use crate::text::Sentence;
use pappaya_syntax::{is_lower_name, is_upper_name};

struct Form {
    shape: &'static str,
    fixed: &'static [&'static str],
}

const SAY_LIKE: [&str; 2] = ["display", "write"];

const FORMS: [Form; 28] = [
    Form {
        shape: "Let N be V.",
        fixed: &["let", "be"],
    },
    Form {
        shape: "Start N at V.",
        fixed: &["start", "at"],
    },
    Form {
        shape: "Set PL to V.",
        fixed: &["set", "to"],
    },
    Form {
        shape: "Add V to PL.",
        fixed: &["add", "to"],
    },
    Form {
        shape: "For each I in L, S.",
        fixed: &["for", "each", "in"],
    },
    Form {
        shape: "For each I from A to B, S.",
        fixed: &["for", "each", "from", "to"],
    },
    Form {
        shape: "While C, S.",
        fixed: &["while"],
    },
    Form {
        shape: "If C, S.",
        fixed: &["if"],
    },
    Form {
        shape: "Depending on V:",
        fixed: &["depending", "on"],
    },
    Form {
        shape: "P using V1, V2 and V3.",
        fixed: &[],
    },
    Form {
        shape: "Work out V.",
        fixed: &["work", "out"],
    },
    Form {
        shape: "Stop.",
        fixed: &["stop"],
    },
    Form {
        shape: "Give back V.",
        fixed: &["give", "back"],
    },
    Form {
        shape: "Do nothing.",
        fixed: &["do", "nothing"],
    },
    Form {
        shape: "Each K is one of: O1, O2 or O3.",
        fixed: &["each", "is", "one", "of"],
    },
    Form {
        shape: "Each K has: F1 (K1), F2 (K2) and F3 (K3).",
        fixed: &["each", "has"],
    },
    Form {
        shape: "The N is V.",
        fixed: &["the", "is"],
    },
    Form {
        shape: "Each K is W when C.",
        fixed: &["each", "is", "when"],
    },
    Form {
        shape: "To P:",
        fixed: &["to"],
    },
    Form {
        shape: "The program gives back K.",
        fixed: &["the", "program", "gives", "back"],
    },
    Form {
        shape: "Say V.",
        fixed: &["say"],
    },
    Form {
        shape: "Ask \"Q\" and call the answer N.",
        fixed: &["ask", "and", "call", "the", "answer"],
    },
    Form {
        shape: "Read a line and call it N.",
        fixed: &["read", "a", "line", "and", "call", "it"],
    },
    Form {
        shape: "Read the rest of the input and call it N.",
        fixed: &[
            "read", "the", "rest", "of", "the", "input", "and", "call", "it",
        ],
    },
    Form {
        shape: "Read the file T and call it N.",
        fixed: &["read", "the", "file", "and", "call", "it"],
    },
    Form {
        shape: "Write V to the file T.",
        fixed: &["write", "to", "the", "file"],
    },
    Form {
        shape: "Rename the file T to U.",
        fixed: &["rename", "the", "file", "to"],
    },
    Form {
        shape: "Otherwise, S.",
        fixed: &["otherwise"],
    },
];

const NEAR_FORMS: [Form; 3] = [
    Form {
        shape: "Add V to PL.",
        fixed: &[INCREASE, INCREASE_BY],
    },
    Form {
        shape: "Say V.",
        fixed: &[SAID_AS_SAY[0]],
    },
    Form {
        shape: "Say V.",
        fixed: &[SAID_AS_SAY[1]],
    },
];

fn forms() -> Vec<&'static Form> {
    let mut all = Vec::new();
    for form in &FORMS {
        all.push(form);
        if near_forms::are_read() {
            all.extend(NEAR_FORMS.iter().filter(|near| near.shape == form.shape));
        }
    }
    all
}

fn fits(r: &Reader<'_, '_>, form: &Form) -> bool {
    if form.fixed.is_empty() {
        let n = r.toks.len();
        let end = r.tops(0, n, "using").into_iter().next().unwrap_or(n);
        return end > 0 && !r.ctx.globals.proc_named(&r.toks[..end]).is_empty();
    }
    if !r.is(0, form.fixed[0]) {
        return false;
    }
    let mut k = 1;
    for word in &form.fixed[1..] {
        match (k..r.toks.len()).find(|&t| r.top(0, t) && r.is(t, word)) {
            Some(found) => k = found + 1,
            None => return false,
        }
    }
    true
}

pub fn nearest_shapes(toks: &[Tok]) -> Vec<&'static str> {
    let first = toks.first().and_then(Tok::word).unwrap_or("");
    let shapes: Vec<&'static str> = forms()
        .into_iter()
        .filter(|form| form.fixed.first() == Some(&first))
        .map(|form| form.shape)
        .collect();
    if shapes.is_empty() {
        vec!["Let N be V.", "If C, S.", "Say V."]
    } else {
        shapes
    }
}

pub fn failure(
    toks: &[Tok],
    ctx: &Ctx<'_>,
    sentence: &Sentence,
    colon: bool,
    spot: Spot,
) -> Refusal {
    if colon
        && !Forms::new(toks, ctx, sentence.id, false, spot)
            .readings()
            .is_empty()
    {
        return Refusal::at_sentence(GCode::G0007, sentence, colon_message(toks, false));
    }
    let r = Reader::new(toks, ctx);
    if spot == Spot::Case && r.are(0, &["if", "it", "is"]) {
        return case_failure(&r, sentence, colon);
    }
    let fitting: Vec<&Form> = forms().into_iter().filter(|form| fits(&r, form)).collect();
    match fitting.first() {
        None => {
            let shapes = nearest_shapes(toks);
            let mut refusal = Refusal::at_sentence(
                GCode::G0001,
                sentence,
                "no form of exact English fits this sentence",
            )
            .trying(said_like(toks, sentence));
            refusal.shapes = shapes;
            refusal
        }
        Some(form) => match form_failure(&r, form) {
            Some(fault) => {
                let unknown = fault.unknown(toks, sentence);
                fault.refused_at(sentence).naming(unknown)
            }
            None => match inner_statement(&r, form) {
                Some(start) => {
                    let inner = with_loop_item(&r, form);
                    failure(&toks[start..], &inner, sentence, false, spot)
                }
                None => {
                    let fault = left_over(&r, form);
                    fault.refused_at(sentence)
                }
            },
        },
    }
}

fn said_like(toks: &[Tok], sentence: &Sentence) -> Vec<Candidate> {
    let first = toks.first().and_then(Tok::word);
    let at = fix::found_at(sentence, toks);
    match (first, at) {
        (Some(word), Some(at)) if SAY_LIKE.contains(&word) => vec![Candidate::of(Edit::Swap {
            from: at,
            to: at + 1,
            words: "say".to_string(),
        })],
        _ => Vec::new(),
    }
}

fn left_over(r: &Reader<'_, '_>, form: &Form) -> Fault {
    let leads_in = matches!(
        form.fixed,
        ["if"] | ["while"] | ["otherwise"] | ["for", "each", ..]
    );
    match first_comma(r, 1) {
        None if leads_in => Fault::comma_missing(),
        Some(_) if leads_in => Fault::step_missing(),
        _ => Fault::missing(),
    }
}

fn case_failure(r: &Reader<'_, '_>, sentence: &Sentence, colon: bool) -> Refusal {
    let n = r.toks.len();
    let end = first_comma(r, 3).unwrap_or(n);
    let forms = Forms::new(r.toks, r.ctx, sentence.id, colon, Spot::Case);
    let Some(binds) = forms.case_binds(end) else {
        let fault = Fault::not_a_case(&r.toks[3..end]);
        return fault.refused_at(sentence);
    };
    if end + 1 >= n {
        let fault = Fault::missing();
        return fault.refused_at(sentence);
    }
    let inner = binds
        .into_iter()
        .fold(r.ctx.clone(), |ctx, bind| ctx.with_local(bind.bound()));
    failure(
        &r.toks[end + 1..],
        &inner,
        sentence,
        false,
        Spot::AfterComma,
    )
}

fn with_loop_item<'g>(r: &Reader<'_, 'g>, form: &Form) -> Ctx<'g> {
    let item_end = match form.fixed {
        ["for", "each", "in"] => first_after(r, 2, "in"),
        ["for", "each", "from", "to"] => first_after(r, 2, "from"),
        _ => None,
    };
    match item_end.and_then(|k| new_name(&r.toks[2..k])) {
        Some(item) => r.ctx.with_local(item.bound()),
        None => r.ctx.clone(),
    }
}

fn first_after(r: &Reader<'_, '_>, from: usize, word: &str) -> Option<usize> {
    r.tops(from, r.toks.len(), word)
        .into_iter()
        .find(|&k| k >= from)
}

fn form_failure(r: &Reader<'_, '_>, form: &Form) -> Option<Fault> {
    let n = r.toks.len();
    match form.fixed {
        ["let", "be"] | ["start", "at"] => {
            let k = first_after(r, 1, form.fixed[1])?;
            new_name_failure(r, 1, k).or_else(|| value_failure(r, k + 1, n))
        }
        ["set", "to"] => {
            let k = first_after(r, 1, "to")?;
            value_failure(r, 1, k).or_else(|| value_failure(r, k + 1, n))
        }
        ["add", "to"] => {
            let k = first_after(r, 1, "to")?;
            value_failure(r, 1, k).or_else(|| value_failure(r, k + 1, n))
        }
        ["for", "each", "in"] => {
            let k = first_after(r, 2, "in")?;
            let end = first_comma(r, k + 1).unwrap_or(n);
            new_name_failure(r, 2, k).or_else(|| value_failure(r, k + 1, end))
        }
        ["for", "each", "from", "to"] => {
            let f = first_after(r, 2, "from")?;
            let t = first_after(r, f + 1, "to")?;
            let end = first_comma(r, t + 1).unwrap_or(n);
            new_name_failure(r, 2, f)
                .or_else(|| value_failure(r, f + 1, t))
                .or_else(|| value_failure(r, t + 1, end))
        }
        ["otherwise"] => None,
        ["while"] | ["if"] => {
            let end = first_comma(r, 1).unwrap_or(n);
            cond_failure_opt(r, 1, end)
        }
        ["depending", "on"] => {
            let end = (2..n)
                .find(|&k| r.top(0, k) && matches!(r.toks[k], Tok::Colon))
                .unwrap_or(n);
            value_failure(r, 2, end)
        }
        [] => call_failure(r),
        ["stop"] | ["do", "nothing"] if n > form.fixed.len() => {
            Some(Fault::extra_words(&r.toks[form.fixed.len()..], form.shape))
        }
        ["work", "out"] => value_failure(r, 2, n),
        ["give", "back"] => value_failure(r, 2, n),
        ["say"] => {
            let (end, _, _) = r.say_endings(1, n).last().copied()?;
            value_failure(r, 1, end)
        }
        ["the", "is"] => {
            let k = first_after(r, 1, "is")?;
            new_name_failure(r, 1, k).or_else(|| Some(Fault::of(GCode::G0003, &r.toks[k + 1..n])))
        }
        ["write", "to", "the", "file"] => {
            let k = first_after(r, 1, "to")?;
            value_failure(r, 1, k).or_else(|| value_failure(r, k + 3, n))
        }
        ["rename", "the", "file", "to"] => {
            let k = first_after(r, 3, "to")?;
            value_failure(r, 3, k).or_else(|| value_failure(r, k + 1, n))
        }
        ["ask", ..] => {
            if !matches!(r.toks.get(1), Some(Tok::Text(_))) {
                return Some(Fault::of(GCode::G0003, &r.toks[1..2.min(n)]));
            }
            new_name_failure(r, 6, n)
        }
        ["read", "the", "file", ..] => {
            let k = first_after(r, 3, "and")?;
            value_failure(r, 3, k).or_else(|| new_name_failure(r, k + 3, n))
        }
        ["read", ..] => new_name_failure(r, form.fixed.len(), n),
        [INCREASE, INCREASE_BY] => {
            let k = first_after(r, 1, INCREASE_BY)?;
            value_failure(r, 1, k).or_else(|| value_failure(r, k + 1, n))
        }
        [word] if SAID_AS_SAY.contains(word) => value_failure(r, 1, n),
        _ => Some(Fault::missing()),
    }
}

fn call_failure(r: &Reader<'_, '_>) -> Option<Fault> {
    let n = r.toks.len();
    match r.tops(0, n, "using").into_iter().next() {
        Some(k) if k + 1 < n => Some(Fault::of(GCode::G0003, &r.toks[k + 1..n])),
        _ => Some(Fault::missing()),
    }
}

fn inner_statement(r: &Reader<'_, '_>, form: &Form) -> Option<usize> {
    let leads_in = matches!(
        form.fixed,
        ["if"] | ["while"] | ["otherwise"] | ["for", "each", ..]
    );
    let comma = first_comma(r, 1)?;
    (leads_in && comma + 1 < r.toks.len()).then_some(comma + 1)
}

fn first_comma(r: &Reader<'_, '_>, from: usize) -> Option<usize> {
    (from..r.toks.len()).find(|&k| r.top(0, k) && matches!(r.toks[k], Tok::Comma))
}

fn new_name_failure(r: &Reader<'_, '_>, i: usize, j: usize) -> Option<Fault> {
    let mut end = j;
    if j > i + 1
        && matches!(r.toks[j - 1], Tok::Close)
        && let Some(open) = r.group_start(j - 1)
        && open > i
        && r.kind(open + 1, j - 1).is_some()
    {
        end = open;
    }
    if j > i + 1
        && matches!(r.toks[j - 1], Tok::Close)
        && let Some(open) = r.group_start(j - 1)
        && open > i
        && r.kind(open + 1, j - 1).is_none()
        && new_name(&r.toks[i..open]).is_some()
    {
        return Some(Fault::unknown_kind(&r.toks[open + 1..j - 1]));
    }
    if new_name(&r.toks[i..end]).is_some() {
        return None;
    }
    Some(Fault::new_name(
        words_failure(&r.toks[i..end]),
        &r.toks[i..end],
    ))
}

fn words_failure(toks: &[Tok]) -> GCode {
    let toks = match toks {
        [first, rest @ ..] if first.is("the") && !rest.is_empty() => rest,
        _ => toks,
    };
    let mut words = Vec::new();
    let mut number = false;
    for tok in toks {
        match tok {
            Tok::Word(w) => words.push(w.clone()),
            Tok::Int(_) | Tok::Decimal(_) => number = true,
            Tok::Quoted(_) => {}
            _ => return GCode::G0003,
        }
    }
    if words.iter().any(|w| is_reserved(w)) {
        return GCode::G0003;
    }
    if number {
        return GCode::G0004;
    }
    name_problem(&words).unwrap_or(GCode::G0005)
}

pub fn value_failure(r: &Reader<'_, '_>, i: usize, j: usize) -> Option<Fault> {
    if i >= j {
        return Some(Fault::missing());
    }
    if !r.whole(i, j).is_empty() {
        return None;
    }
    if r.group(i, j) {
        return value_failure(r, i + 1, j - 1);
    }
    for k in (i + 1..j.saturating_sub(1)).filter(|&k| r.top(i, k)) {
        let width = if r.is(k, "plus") || r.is(k, "minus") || r.is(k, "times") {
            1
        } else if r.are(k, &["divided", "by"]) || r.are(k, &["followed", "by"]) {
            2
        } else {
            continue;
        };
        if r.is(i, "the") && r.are(i + 1, &["remainder", "of"]) {
            break;
        }
        return value_failure(r, i, k).or_else(|| value_failure(r, k + width, j));
    }
    if matches!(
        r.toks[i],
        Tok::Int(_) | Tok::Decimal(_) | Tok::BadNumber(_) | Tok::Text(_) | Tok::BadText(_)
    ) {
        return Some(Fault::of(GCode::G0003, &r.toks[i..j]));
    }
    let inner = if r.is(i, "some") && j > i + 1 {
        value_failure(r, i + 1, j)
    } else if r.are(i, &["a", "list", "of"]) && j > i + 3 {
        list_failure(r, i, j)
    } else {
        None
    };
    if inner.is_some() {
        return inner;
    }
    let code = if let [Tok::Quoted(name)] = &r.toks[i..j]
        && (is_lower_name(name) || is_upper_name(name))
    {
        GCode::G0005
    } else {
        words_failure(&r.toks[i..j])
    };
    let mut fault = Fault::of(code, &r.toks[i..j]);
    if matches!(fault.why, Why::Unknown) && r.ctx.area == Area::Adjective {
        fault.why = Why::OutsideAdjective;
    }
    if matches!(fault.why, Why::Unknown) {
        fault.near = near_name(r, i, j);
    }
    Some(fault)
}

fn near_name(r: &Reader<'_, '_>, i: usize, j: usize) -> Option<Near> {
    let [the, rest @ ..] = &r.toks[i..j] else {
        return None;
    };
    let words: Option<Vec<&str>> = rest.iter().map(Tok::word).collect();
    let written = words.filter(|w| the.is("the") && !w.is_empty())?.join(" ");
    let locals = r
        .ctx
        .locals
        .iter()
        .filter(|local| !local.quoted)
        .map(|local| spoken_key(&local.strict));
    let constants = r
        .ctx
        .globals
        .constants
        .keys()
        .filter(|key| !key.starts_with('\''))
        .cloned();
    Some(Near {
        at: (i, j),
        written,
        known: locals.chain(constants).collect(),
    })
}

fn list_failure(r: &Reader<'_, '_>, i: usize, j: usize) -> Option<Fault> {
    let cuts: Vec<usize> = (i + 3..j)
        .filter(|&k| r.top(i, k) && (matches!(r.toks[k], Tok::Comma) || r.is(k, "and")))
        .collect();
    let mut start = i + 3;
    for &cut in cuts.iter().chain([j].iter()) {
        if let Some(fault) = value_failure(r, start, cut) {
            return Some(fault);
        }
        start = cut + 1;
    }
    let ends_with_and = cuts.last().is_none_or(|&last| r.is(last, "and"));
    (!ends_with_and).then(|| Fault::list_without_and(&r.toks[i..j]))
}

fn cond_failure_opt(r: &Reader<'_, '_>, i: usize, j: usize) -> Option<Fault> {
    if !r.cond(i, j).is_empty() {
        return None;
    }
    Some(cond_failure(r, i, j))
}

pub fn cond_failure(r: &Reader<'_, '_>, i: usize, j: usize) -> Fault {
    let cut = (i + 1..j).find(|&k| r.top(i, k) && (r.is(k, "and") || r.is(k, "or")));
    if let Some(cut) = cut {
        if r.cond(i, cut).is_empty() {
            return cond_failure(r, i, cut);
        }
        return cond_failure(r, cut + 1, j);
    }
    if r.group(i, j) {
        return cond_failure(r, i + 1, j - 1);
    }
    let verbs = ["is", "are", "contains", "does", "starts"];
    let Some(k) = (i + 1..j).find(|&k| r.top(i, k) && verbs.iter().any(|v| r.is(k, v))) else {
        return Fault::not_a_condition(&r.toks[i..j]);
    };
    if let Some(code) = value_failure(r, i, k) {
        return code;
    }
    let mut start = k + 1;
    if let Some(fault) = negated_order(r, k, start, j) {
        return fault;
    }
    let mut end = j;
    if let Some((open, _)) = r.trailing_note(start, j) {
        end = open;
    }
    let prefixes: [&[&str]; 13] = [
        &["more", "than"],
        &["less", "than"],
        &["fewer", "than"],
        &["at", "least"],
        &["at", "most"],
        &["no", "less", "than"],
        &["no", "fewer", "than"],
        &["no", "more", "than"],
        &["up", "to"],
        &["over"],
        &["under"],
        &["exactly"],
        &["not"],
    ];
    for words in prefixes {
        if r.are(start, words) {
            start += words.len();
            break;
        }
    }
    for words in [&["or", "more"][..], &["or", "less"], &["or", "fewer"]] {
        if end >= start + 3 && r.are(end - 2, words) {
            end -= 2;
        }
    }
    if r.is(k, "does") || r.is(k, "starts") {
        start = (k + 1..j)
            .find(|&t| r.is(t, "contain") || r.is(t, "with"))
            .map_or(j, |t| t + 1);
    }
    if let Some(code) = value_failure(r, start, end) {
        return code;
    }
    Fault::of(GCode::G0003, &r.toks[k..j])
}

fn negated_order(r: &Reader<'_, '_>, k: usize, start: usize, j: usize) -> Option<Fault> {
    let orders: [&[&str]; 5] = [
        &["more", "than"],
        &["less", "than"],
        &["fewer", "than"],
        &["at", "least"],
        &["at", "most"],
    ];
    let negated =
        r.is(k, "is") && r.is(start, "not") && orders.iter().any(|words| r.are(start + 1, words));
    negated.then(|| Fault::negated_order(&r.toks[k..j]))
}

pub struct Fault {
    pub code: GCode,
    run: Vec<Tok>,
    why: Why,
    near: Option<Near>,
}

struct Near {
    at: (usize, usize),
    written: String,
    known: Vec<String>,
}

enum Why {
    CommasInNumber(String),
    BadWord(String),
    NumberGlued(String),
    BadText(String),
    CurlyText(String),
    TextOverLines,
    BadQuoted(String),
    NotACondition,
    NegatedOrder,
    CannotNameNew,
    QuotedNotAValueName(String),
    Missing,
    StepMissing,
    CommaMissing,
    ExtraWords(&'static str),
    NumberInName,
    LimitWord(String),
    CoreKind(String),
    Unknown,
    OutsideAdjective,
    NoteDoesNotFit(String),
    TooLarge,
    NumberWithWords,
    NotThisKind,
    Reserved(String),
    NotOneValue,
    NotACase,
    UnknownCase,
    ListWithoutAnd,
    UnknownKind,
    Other,
}

impl Fault {
    fn of(code: GCode, toks: &[Tok]) -> Fault {
        Fault {
            code,
            run: toks.to_vec(),
            why: Why::of(code, toks),
            near: None,
        }
    }

    fn new_name(code: GCode, toks: &[Tok]) -> Fault {
        let why = match (Why::bad_token(toks), toks) {
            (Some(why), _) => why,
            (None, []) => Why::Missing,
            (None, [Tok::Quoted(quoted)]) => Why::QuotedNotAValueName(quoted.clone()),
            (None, _) => Why::in_a_new_name(toks),
        };
        Fault {
            code,
            run: toks.to_vec(),
            why,
            near: None,
        }
    }

    fn missing() -> Fault {
        Fault::of(GCode::G0003, &[])
    }

    fn step_missing() -> Fault {
        Fault {
            code: GCode::G0003,
            run: Vec::new(),
            why: Why::StepMissing,
            near: None,
        }
    }

    fn comma_missing() -> Fault {
        Fault {
            code: GCode::G0003,
            run: Vec::new(),
            why: Why::CommaMissing,
            near: None,
        }
    }

    fn extra_words(toks: &[Tok], shape: &'static str) -> Fault {
        Fault {
            code: GCode::G0003,
            run: toks.to_vec(),
            why: Why::ExtraWords(shape),
            near: None,
        }
    }

    fn not_a_condition(toks: &[Tok]) -> Fault {
        let why = match (Why::bad_token(toks), toks) {
            (Some(why), _) => why,
            (None, []) => Why::Missing,
            (None, _) => Why::NotACondition,
        };
        Fault {
            code: GCode::G0003,
            run: toks.to_vec(),
            why,
            near: None,
        }
    }

    fn not_a_case(toks: &[Tok]) -> Fault {
        let words: Option<Vec<String>> =
            toks.iter().map(|t| t.word().map(str::to_string)).collect();
        let unknown = words.is_some_and(|words| {
            !words.is_empty()
                && !words.iter().any(|w| is_reserved(w))
                && name_problem(&words).is_none()
        });
        let (code, why) = match Why::bad_token(toks) {
            Some(why) => (GCode::G0003, why),
            None if toks.is_empty() => (GCode::G0003, Why::Missing),
            None if unknown => (GCode::G0005, Why::UnknownCase),
            None => (GCode::G0003, Why::NotACase),
        };
        Fault {
            code,
            run: toks.to_vec(),
            why,
            near: None,
        }
    }

    fn unknown_kind(toks: &[Tok]) -> Fault {
        Fault {
            code: GCode::G0003,
            run: toks.to_vec(),
            why: Why::UnknownKind,
            near: None,
        }
    }

    fn list_without_and(toks: &[Tok]) -> Fault {
        Fault {
            code: GCode::G0003,
            run: toks.to_vec(),
            why: Why::ListWithoutAnd,
            near: None,
        }
    }

    fn negated_order(toks: &[Tok]) -> Fault {
        Fault {
            code: GCode::G0003,
            run: toks.to_vec(),
            why: Why::NegatedOrder,
            near: None,
        }
    }

    pub fn refused_at(self, sentence: &Sentence) -> Refusal {
        let blamed = Blamed::run(sentence, &self.run);
        Refusal::at_sentence(self.code, sentence, self.message()).blaming(blamed)
    }

    fn unknown(&self, toks: &[Tok], sentence: &Sentence) -> Option<Unknown> {
        let near = self.near.as_ref()?;
        let base = fix::found_at(sentence, toks)?;
        Some(Unknown {
            from: base + near.at.0,
            to: base + near.at.1,
            written: near.written.clone(),
            known: near.known.clone(),
        })
    }

    pub fn message(&self) -> String {
        let words = &shown(&self.run);
        match &self.why {
            Why::CommasInNumber(raw) => {
                format!("`{raw}` is not a number exact English reads: a whole number has no commas")
            }
            Why::BadWord(raw) if worded_as_before() => format!(
                "`{raw}` is not a word exact English reads: a word is a letter from a to z followed by letters and digits, and a name of other characters is quoted"
            ),
            Why::BadWord(raw) => format!(
                "`{raw}` is not a word exact English reads: {} is not a letter from a to z or a digit, and a name of other characters is quoted",
                first_foreign(raw)
            ),
            Why::NumberGlued(raw) => format!(
                "`{raw}` joins a number to other letters: a number stands alone, and a time or a unit is not a kind of exact English"
            ),
            Why::BadText(raw) => format!(
                "`{raw}` is not a text exact English reads: a text ends with a double quote, and its only escapes are \\n, \\t, \\\" and \\\\"
            ),
            Why::CurlyText(raw) => format!(
                "`{raw}` is not a text exact English reads: a text is written between straight double quotes, \"like this\""
            ),
            Why::TextOverLines => {
                "a text ends on the line it starts on, and this one does not".to_string()
            }
            Why::BadQuoted(raw) => format!(
                "`{raw}` is not a quoted name: the quotes hold one name, spelled as the strict code spells it"
            ),
            Why::NotACondition => format!(
                "`{words}` is not a condition: a condition compares with is, are, contains, starts with or more than, or tests an adjective, and each side of and and or is a whole condition"
            ),
            Why::NegatedOrder => format!(
                "`{words}` puts not before a comparison of order, which exact English does not read: each comparison of order has its own opposite"
            ),
            Why::CannotNameNew => format!(
                "`{words}` cannot name something new: a new name is \"the\" and words, none of them a reserved word, a number or a limit word"
            ),
            Why::QuotedNotAValueName(quoted) => crate::defs::quoted_name_message(quoted, "value"),
            Why::Missing => "a value is missing here".to_string(),
            Why::StepMissing => "a step is missing after the comma".to_string(),
            Why::CommaMissing => {
                "a comma comes before the step, and this sentence has none".to_string()
            }
            Why::ExtraWords(shape) => format!(
                "`{words}` comes after the end of the form {}, which takes nothing more",
                shape.trim_end_matches('.')
            ),
            Why::NumberInName => {
                format!("`{words}` has a number or a limit word in it, which a name cannot have")
            }
            Why::Unknown => format!(
                "nothing named `{words}` exists here: a name is made in an earlier sentence"
            ),
            Why::OutsideAdjective => format!(
                "an adjective sees only its own value and the program's constants, and `{words}` is neither"
            ),
            Why::NoteDoesNotFit(note) => format!("the note `{note}` does not fit `{words}`"),
            Why::TooLarge => format!(
                "`{words}` is past the largest number exact English holds, which is {} for a whole number",
                i64::MAX
            ),
            Why::NumberWithWords => format!(
                "in `{words}` a number has words after it: a time, a date or a unit is not a kind of exact English yet"
            ),
            Why::NotThisKind => format!("`{words}` is not a value this place takes"),
            Why::Reserved(word) if worded_as_before() => format!(
                "`{words}` uses `{word}`, a word exact English keeps for its own forms, so a name in words cannot hold it"
            ),
            Why::Reserved(word) => format!(
                "`{words}` uses `{word}`, a reserved word: exact English keeps it for its own forms, so a name in words cannot hold it"
            ),
            Why::LimitWord(word) => format!(
                "`{words}` uses `{word}`, a limit word: exact English keeps it for limits, so a name in words cannot hold it"
            ),
            Why::CoreKind(name) => format!(
                "`{words}` uses '{name}', the name of a kind built into the core, so it cannot name a value"
            ),
            Why::NotOneValue => format!("`{words}` does not read as one value"),
            Why::NotACase => format!(
                "`{words}` is not a case exact English reads: a case is one number, text, true or false or option, no value, some N, success with N, failure with N or anything, and a range or any other condition is tested with if, not with a depending on"
            ),
            Why::UnknownCase => format!(
                "`{words}` is not an option of any kind the program defines: a case names an option of the value's kind"
            ),
            Why::ListWithoutAnd => format!(
                "`{words}` is not a list exact English reads: and comes before the last item of a list"
            ),
            Why::UnknownKind => crate::defs::not_a_kind(words),
            Why::Other => self.code.meaning().to_string(),
        }
    }
}

impl Why {
    fn of(code: GCode, toks: &[Tok]) -> Why {
        if let Some(why) = Why::bad_token(toks) {
            return why;
        }
        if toks.is_empty() {
            return Why::Missing;
        }
        match code {
            GCode::G0001 => Why::NotACondition,
            GCode::G0004 => Why::NumberInName,
            GCode::G0005 => Why::Unknown,
            GCode::G0003 => Why::of_value(toks),
            _ => Why::Other,
        }
    }

    fn in_a_new_name(toks: &[Tok]) -> Why {
        if worded_as_before() {
            return Why::CannotNameNew;
        }
        let named = match toks {
            [first, rest @ ..] if first.is("the") => rest,
            _ => toks,
        };
        let kept = |word: &&str| is_reserved(word) && *word != "the";
        named
            .iter()
            .find_map(|tok| match tok {
                Tok::Word(word) if kept(&word.as_str()) => Some(Why::Reserved(word.clone())),
                Tok::Word(word) if is_limit(word) => Some(Why::LimitWord(word.clone())),
                Tok::Quoted(name) if is_builtin_type(name) => Some(Why::CoreKind(name.clone())),
                _ => None,
            })
            .unwrap_or(Why::CannotNameNew)
    }

    fn bad_token(toks: &[Tok]) -> Option<Why> {
        toks.iter().find_map(|tok| match tok {
            Tok::BadNumber(raw) if raw.contains(',') => Some(Why::CommasInNumber(raw.clone())),
            Tok::BadNumber(raw) => Some(Why::NumberGlued(raw.clone())),
            Tok::BadWord(raw) => Some(Why::BadWord(raw.clone())),
            Tok::BadText(raw) if raw.starts_with(OPENING_CURLY) => {
                Some(Why::CurlyText(raw.clone()))
            }
            Tok::BadText(raw) if raw.contains('\n') => Some(Why::TextOverLines),
            Tok::BadText(raw) => Some(Why::BadText(raw.clone())),
            Tok::BadQuoted(raw) => Some(Why::BadQuoted(raw.clone())),
            _ => None,
        })
    }

    fn of_value(toks: &[Tok]) -> Why {
        if let Some(note) = trailing_note(toks) {
            return Why::NoteDoesNotFit(note);
        }
        match toks {
            [Tok::Int(digits)] if digits.parse::<i64>().is_err() => return Why::TooLarge,
            [Tok::Decimal(digits)] if digits.parse::<f64>().is_ok_and(|d| !d.is_finite()) => {
                return Why::TooLarge;
            }
            [Tok::Int(_) | Tok::Decimal(_), Tok::Word(_), ..] => return Why::NumberWithWords,
            [
                Tok::Int(_) | Tok::Decimal(_) | Tok::Text(_) | Tok::Other('-'),
                ..,
            ] => {
                return Why::NotThisKind;
            }
            _ => {}
        }
        let starts_a_phrase = toks.len() > 2 && toks[0].is("the");
        match reserved_word(toks) {
            Some(word) if !starts_a_phrase => Why::Reserved(word),
            _ => Why::NotOneValue,
        }
    }
}

fn first_foreign(raw: &str) -> String {
    match raw
        .chars()
        .find(|c| !c.is_ascii_alphanumeric() && *c != '-')
    {
        Some('_') => "an underscore".to_string(),
        Some(c) if c.is_ascii() => format!("`{c}`"),
        Some(c) => format!("`{c}` (U+{:04X})", u32::from(c)),
        None => format!("`{raw}`"),
    }
}

fn reserved_word(toks: &[Tok]) -> Option<String> {
    toks.iter().find_map(|tok| match tok {
        Tok::Word(word) if is_reserved(word) && word != "the" => Some(word.clone()),
        _ => None,
    })
}

fn trailing_note(toks: &[Tok]) -> Option<String> {
    let close = toks.len().checked_sub(1)?;
    if !matches!(toks[close], Tok::Close) {
        return None;
    }
    let open = toks.iter().rposition(|t| matches!(t, Tok::Open))?;
    let inner = &toks[open + 1..close];
    note_in(inner)?;
    let words: Vec<String> = inner.iter().map(Tok::spelled).collect();
    Some(format!("({})", words.join(" ")))
}

fn shown(toks: &[Tok]) -> String {
    toks.iter()
        .map(Tok::spelled)
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" ,", ",")
        .replace("( ", "(")
        .replace(" )", ")")
}
