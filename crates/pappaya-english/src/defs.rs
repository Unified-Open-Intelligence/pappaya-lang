use crate::ir::{Bound, Choice, Constant, KindIr, Param, Record, Val};
use crate::lex::Tok;
use crate::names::{
    KIND_WORDS, STATEMENT_HEADS, is_reserved_builtin_name, lower_name, name_problem, upper_name,
};
use crate::reader::Reader;
use crate::refusal::GCode;
use crate::scope::{Area, Ctx, Globals, OptionDef, ProcInfo, quoted_key, word_key};
use pappaya_syntax::{NameFault, is_lower_name, is_option_name, is_upper_name, lower_name_fault};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefKind {
    Choice,
    Record,
    Adjective,
    Constant,
    Procedure,
    Program,
}

pub fn def_kind(toks: &[Tok]) -> Option<DefKind> {
    let first = toks.first()?;
    if first.is("to") {
        return Some(DefKind::Procedure);
    }
    if first.is("the") {
        if toks.len() >= 4 && toks[1].is("program") && toks[2].is("gives") && toks[3].is("back") {
            return Some(DefKind::Program);
        }
        return Some(DefKind::Constant);
    }
    if first.is("each") {
        let has = toks.iter().position(|t| t.is("has"));
        let is = toks.iter().position(|t| t.is("is"));
        return match (has, is) {
            (Some(h), Some(i)) if h < i => Some(DefKind::Record),
            (Some(_), None) => Some(DefKind::Record),
            (_, Some(i))
                if toks.get(i + 1).is_some_and(|t| t.is("one"))
                    && toks.get(i + 2).is_some_and(|t| t.is("of")) =>
            {
                Some(DefKind::Choice)
            }
            (_, Some(_)) => Some(DefKind::Adjective),
            _ => Some(DefKind::Adjective),
        };
    }
    None
}

pub struct KindHead {
    pub key: String,
    pub words: Option<Vec<String>>,
    pub strict: String,
}

pub fn kind_head(toks: &[Tok]) -> Result<KindHead, GCode> {
    match toks {
        [Tok::Quoted(name)] if is_upper_name(name) => Ok(KindHead {
            key: quoted_key(name),
            words: None,
            strict: name.clone(),
        }),
        [Tok::BadQuoted(_)] | [Tok::Quoted(_)] => Err(GCode::G0003),
        _ => {
            let words: Vec<String> = toks
                .iter()
                .map(|t| t.word().map(str::to_string))
                .collect::<Option<_>>()
                .ok_or(GCode::G0003)?;
            if let Some(code) = name_problem(&words) {
                return Err(code);
            }
            if words.iter().any(|w| KIND_WORDS.contains(&w.as_str())) {
                return Err(GCode::G0006);
            }
            Ok(KindHead {
                key: word_key(&words),
                strict: upper_name(&words),
                words: Some(words),
            })
        }
    }
}

pub fn head_end(toks: &[Tok]) -> usize {
    toks.iter()
        .position(|t| t.is("is") || t.is("has"))
        .unwrap_or(toks.len())
}

pub fn option_name(toks: &[Tok], kind: &str) -> Result<(Option<String>, String), GCode> {
    match toks {
        [Tok::Quoted(name)] => match name.split_once('.') {
            Some((owner, option)) if owner == kind && is_option_name(option) => {
                Ok((None, option.to_string()))
            }
            _ => Err(GCode::G0003),
        },
        _ => {
            let words: Vec<String> = toks
                .iter()
                .map(|t| t.word().map(str::to_string))
                .collect::<Option<_>>()
                .ok_or(GCode::G0003)?;
            if let Some(code) = name_problem(&words) {
                return Err(code);
            }
            if matches!(words.as_slice(), [w] if ["missing", "denied", "binary", "failed"].contains(&w.as_str()))
            {
                return Err(GCode::G0006);
            }
            Ok((Some(word_key(&words)), upper_name(&words)))
        }
    }
}

pub type NamedOptions = Vec<(Option<String>, OptionDef)>;

pub fn choice(
    r: &Reader<'_, '_>,
    head: &KindHead,
    sentence: usize,
) -> Result<(Choice, NamedOptions), GCode> {
    let n = r.toks.len();
    let is = head_end(r.toks);
    if !r.are(is, &["is", "one", "of"]) || !matches!(r.toks.get(is + 3), Some(Tok::Colon)) {
        return Err(GCode::G0001);
    }
    let colon = is + 3;
    let mut options = Vec::new();
    let mut defs = Vec::new();
    let ranges = option_ranges(r, colon + 1, n).ok_or(GCode::G0003)?;
    for (a, b) in ranges {
        let (name_end, kinds) = if matches!(r.toks[b - 1], Tok::Close) {
            let open = r.group_start(b - 1).ok_or(GCode::G0003)?;
            (open, option_kinds(r, open + 1, b - 1)?)
        } else {
            (b, Vec::new())
        };
        let (key, option) = option_name(&r.toks[a..name_end], &head.strict)?;
        defs.push((
            key,
            OptionDef {
                kind: head.strict.clone(),
                option: option.clone(),
                arity: kinds.len(),
            },
        ));
        options.push((option, kinds));
    }
    Ok((
        Choice {
            sentence,
            name: head.strict.clone(),
            options,
        },
        defs,
    ))
}

fn option_kinds(r: &Reader<'_, '_>, i: usize, j: usize) -> Result<Vec<KindIr>, GCode> {
    let readings: Vec<Vec<KindIr>> = r
        .series(i, j, None, |x, y| r.kind(x, y).is_some())
        .into_iter()
        .filter_map(|parts| parts.into_iter().map(|(x, y)| r.kind(x, y)).collect())
        .collect();
    match readings.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(GCode::G0003),
        _ => Err(GCode::G0002),
    }
}

fn option_ranges(r: &Reader<'_, '_>, i: usize, j: usize) -> Option<Vec<(usize, usize)>> {
    let seps: Vec<usize> = (i..j)
        .filter(|&k| r.top(i, k) && (matches!(r.toks[k], Tok::Comma) || r.is(k, "or")))
        .collect();
    if let Some((&last, rest)) = seps.split_last()
        && (!r.is(last, "or") || rest.iter().any(|&k| !matches!(r.toks[k], Tok::Comma)))
    {
        return None;
    }
    let mut out = Vec::new();
    let mut start = i;
    for &k in &seps {
        if k <= start {
            return None;
        }
        out.push((start, k));
        start = k + 1;
    }
    if start >= j {
        return None;
    }
    out.push((start, j));
    Some(out)
}

pub fn record(r: &Reader<'_, '_>, head: &KindHead, sentence: usize) -> Result<Record, HeadFault> {
    let n = r.toks.len();
    let has = head_end(r.toks);
    if r.are(has, &["has", "no", "fields"]) && n == has + 3 {
        return Ok(Record {
            sentence,
            name: head.strict.clone(),
            fields: Vec::new(),
        });
    }
    if !matches!(r.toks.get(has + 1), Some(Tok::Colon)) {
        return Err(fault(GCode::G0001, FIELDS));
    }
    if let Some(fault) = name_fault(r, has + 2, n, "field") {
        return Err(fault);
    }
    let mut fields = Vec::new();
    let ranges = r.series(has + 2, n, None, |a, b| typed_name(r, a, b).is_some());
    let ranges = ranges
        .into_iter()
        .find(|ranges| ranges.iter().all(|&(a, b)| typed_name(r, a, b).is_some()))
        .ok_or(fault(GCode::G0003, FIELDS))?;
    for (a, b) in ranges {
        let (name, kind, mode) = typed_name(r, a, b).ok_or(fault(GCode::G0003, FIELDS))?;
        if mode.is_some() {
            return Err(fault(GCode::G0003, FIELDS));
        }
        fields.push((name, kind));
    }
    Ok(Record {
        sentence,
        name: head.strict.clone(),
        fields,
    })
}

pub fn typed_name(
    r: &Reader<'_, '_>,
    a: usize,
    b: usize,
) -> Option<(String, KindIr, Option<&'static str>)> {
    if b <= a + 1 || !matches!(r.toks[b - 1], Tok::Close) {
        return None;
    }
    let open = r.group_start(b - 1)?;
    if open <= a {
        return None;
    }
    let strict = field_name(&r.toks[a..open])?;
    let (kind_end, mode) =
        if r.are(b - 3, &[]) && b >= open + 4 && matches!(r.toks[b - 3], Tok::Comma) {
            match r.toks[b - 2].word() {
                Some("changed") => (b - 3, Some("changed")),
                Some("taken") => (b - 3, Some("taken")),
                _ => (b - 1, None),
            }
        } else {
            (b - 1, None)
        };
    let kind = r.kind(open + 1, kind_end)?;
    Some((strict, kind, mode))
}

pub fn field_name(toks: &[Tok]) -> Option<String> {
    match toks {
        [Tok::Quoted(name)] if is_lower_name(name) => Some(name.clone()),
        _ => {
            let words: Vec<String> = toks
                .iter()
                .map(|t| t.word().map(str::to_string))
                .collect::<Option<_>>()?;
            if name_problem(&words).is_some() {
                return None;
            }
            Some(lower_name(&words))
        }
    }
}

pub fn constant(r: &Reader<'_, '_>, sentence: usize) -> Result<(String, String, Constant), GCode> {
    let n = r.toks.len();
    let is = r.tops(1, n, "is").into_iter().next().ok_or(GCode::G0001)?;
    let (key, strict) = match &r.toks[1..is] {
        [Tok::Quoted(name)] if is_upper_name(name) => (quoted_key(name), name.clone()),
        toks => {
            let words: Vec<String> = toks
                .iter()
                .map(|t| t.word().map(str::to_string))
                .collect::<Option<_>>()
                .ok_or(GCode::G0003)?;
            if let Some(code) = name_problem(&words) {
                return Err(code);
            }
            (word_key(&words), upper_name(&words))
        }
    };
    let value = r
        .term(is + 1, n)
        .into_iter()
        .find(|v| !matches!(v, Val::Nothing))
        .ok_or(GCode::G0003)?;
    Ok((
        key,
        strict.clone(),
        Constant {
            sentence,
            name: strict,
            value,
        },
    ))
}

pub struct ProcHead {
    pub key: String,
    pub strict: String,
    pub params: Vec<Param>,
    pub giving: Option<KindIr>,
}

pub struct HeadFault {
    pub code: GCode,
    pub message: String,
}

const PROCEDURE_NAME: &str = "this procedure cannot be named so: a procedure's name is plain words that do not begin like a form of exact English and hold no reserved word";
const MAIN_TAKEN: &str =
    "'main' names the program's own main, made from its statements, so it names no other procedure";
const PROCEDURE_NAME_TAKEN: &str =
    "this procedure's name is a built-in's, so it names no other procedure";
const FIELDS: &str = "these fields cannot be read: each field is a name with its kind in brackets, and changed or taken mark only a procedure's parameters";
const PARAMETERS: &str = "a parameter is a name with its kind in brackets";
const ADJECTIVE_FORM: &str = "an adjective is a kind, the adjective's words, when, and a condition";
const ADJECTIVE_WORDS: &str =
    "an adjective is named in plain words, none of them a reserved word, a number or a limit word";

fn fault(code: GCode, message: &str) -> HeadFault {
    HeadFault {
        code,
        message: message.to_string(),
    }
}

struct HeadParts {
    giving: Option<usize>,
    end: usize,
    using: Option<usize>,
}

fn head_parts(r: &Reader<'_, '_>) -> HeadParts {
    let n = r.toks.len();
    let giving =
        (1..n).find(|&k| r.top(0, k) && matches!(r.toks[k], Tok::Comma) && r.is(k + 1, "giving"));
    let end = giving.unwrap_or(n);
    let using = r.tops(1, end, "using").into_iter().next();
    HeadParts { giving, end, using }
}

fn head_params(r: &Reader<'_, '_>, parts: &HeadParts) -> Result<Vec<Param>, HeadFault> {
    let Some(u) = parts.using else {
        return Ok(Vec::new());
    };
    let ranges = r
        .series(u + 1, parts.end, None, |a, b| typed_name(r, a, b).is_some())
        .into_iter()
        .find(|ranges| ranges.iter().all(|&(a, b)| typed_name(r, a, b).is_some()))
        .ok_or_else(|| parameters_fault(r, u + 1, parts.end))?;
    ranges
        .into_iter()
        .map(|(a, b)| {
            let (name, kind, mode) = typed_name(r, a, b).ok_or(fault(GCode::G0003, PARAMETERS))?;
            Ok(Param {
                name,
                quoted: matches!(r.toks[a], Tok::Quoted(_)),
                kind,
                changed: mode == Some("changed"),
                taken: mode == Some("taken"),
            })
        })
        .collect()
}

fn parameters_fault(r: &Reader<'_, '_>, i: usize, j: usize) -> HeadFault {
    if let Some(fault) = name_fault(r, i, j, "parameter") {
        return fault;
    }
    let unread_kind = r
        .series(i, j, None, |a, b| named_before_kind(r, a, b).is_some())
        .into_iter()
        .find_map(|ranges| {
            if !ranges
                .iter()
                .all(|&(a, b)| named_before_kind(r, a, b).is_some())
            {
                return None;
            }
            ranges.into_iter().find_map(|(a, b)| {
                let open = r.group_start(b - 1)?;
                typed_name(r, a, b)
                    .is_none()
                    .then(|| words_of(&r.toks[open + 1..b - 1]))
            })
        });
    match unread_kind {
        Some(kind) => HeadFault {
            code: GCode::G0003,
            message: format!(
                "{}, and changed or taken follow a parameter's kind only when the procedure changes or takes the value",
                not_a_kind(&kind)
            ),
        },
        None => fault(GCode::G0003, PARAMETERS),
    }
}

fn name_fault(r: &Reader<'_, '_>, i: usize, j: usize, what: &str) -> Option<HeadFault> {
    let before_kind = |a: usize, b: usize| {
        b > a + 1
            && matches!(r.toks[b - 1], Tok::Close)
            && r.group_start(b - 1).is_some_and(|open| {
                open > a
                    && !r.toks[a..open]
                        .iter()
                        .any(|t| matches!(t, Tok::Open | Tok::Close | Tok::Comma) || t.is("and"))
            })
    };
    let ranges = r
        .series(i, j, None, before_kind)
        .into_iter()
        .filter(|ranges| ranges.iter().all(|&(a, b)| before_kind(a, b)))
        .max_by_key(Vec::len)?;
    ranges.into_iter().find_map(|(a, b)| {
        let open = r.group_start(b - 1)?;
        let name = &r.toks[a..open];
        if field_name(name).is_some() {
            return None;
        }
        Some(match name {
            [Tok::Quoted(quoted)] => quoted_name_fault(quoted, what),
            _ => {
                let words: Vec<String> = name
                    .iter()
                    .filter_map(|t| t.word().map(str::to_string))
                    .collect();
                let code = name_problem(&words).unwrap_or(GCode::G0003);
                let spelled = words_of(name);
                let message = match code {
                    GCode::G0004 => format!(
                        "`{spelled}` has a number or a limit word in it, which the name of a {what} cannot have"
                    ),
                    _ => format!(
                        "`{spelled}` cannot name a {what}: a name is plain words of letters and digits, each beginning with a letter, or one lower name in quotes"
                    ),
                };
                HeadFault { code, message }
            }
        })
    })
}

fn quoted_name_fault(quoted: &str, what: &str) -> HeadFault {
    HeadFault {
        code: GCode::G0003,
        message: quoted_name_message(quoted, what),
    }
}

pub fn quoted_name_message(quoted: &str, what: &str) -> String {
    if crate::names::is_builtin_type(quoted) && !crate::legacy::worded_as_before() {
        return format!(
            "'{quoted}' is the name of a kind built into the core, so it never names a {what}"
        );
    }
    match lower_name_fault(quoted) {
        Some(NameFault::Keyword | NameFault::ReservedForEffects) => {
            format!(
                "'{quoted}' is a word the language keeps for itself, so it never names a {what}"
            )
        }
        Some(NameFault::StartsUpper) => format!(
            "'{quoted}' starts with a capital letter, and a quoted name for a {what} starts with a small letter or _"
        ),
        _ => format!(
            "'{quoted}' is not one name: a quoted name for a {what} is one word of letters, digits and _, starting with a small letter, or with _ and at least one more of them"
        ),
    }
}

pub fn not_a_kind(words: &str) -> String {
    format!("`{words}` is not a kind exact English knows")
}

pub fn words_of(toks: &[Tok]) -> String {
    toks.iter().map(Tok::spelled).collect::<Vec<_>>().join(" ")
}

fn named_before_kind(r: &Reader<'_, '_>, a: usize, b: usize) -> Option<Bound> {
    if b <= a + 1 || !matches!(r.toks[b - 1], Tok::Close) {
        return None;
    }
    let open = r.group_start(b - 1)?;
    let strict = (open > a).then(|| field_name(&r.toks[a..open])).flatten()?;
    Some(Bound {
        strict,
        quoted: matches!(r.toks[a], Tok::Quoted(_)),
    })
}

pub fn procedure_head(r: &Reader<'_, '_>) -> Result<ProcHead, HeadFault> {
    let parts = head_parts(r);
    let name_end = parts.using.unwrap_or(parts.end);
    let (key, strict) = procedure_name(&r.toks[1..name_end])?;
    let params = head_params(r, &parts)?;
    let giving = match parts.giving {
        Some(k) => Some(r.kind(k + 2, r.toks.len()).ok_or_else(|| HeadFault {
            code: GCode::G0003,
            message: not_a_kind(&words_of(&r.toks[k + 2..])),
        })?),
        None => None,
    };
    Ok(ProcHead {
        key,
        strict,
        params,
        giving,
    })
}

fn procedure_name(toks: &[Tok]) -> Result<(String, String), HeadFault> {
    let named = fault(GCode::G0003, PROCEDURE_NAME);
    match toks {
        [Tok::Quoted(name)] if name == "main" => Err(fault(GCode::G0006, MAIN_TAKEN)),
        [Tok::Quoted(name)] if is_lower_name(name) => Ok((quoted_key(name), name.clone())),
        [Tok::Quoted(name)] => Err(quoted_name_fault(name, "procedure")),
        [Tok::BadQuoted(_)] => Err(named),
        toks => {
            let words: Vec<String> = toks
                .iter()
                .map(|t| t.word().map(str::to_string))
                .collect::<Option<_>>()
                .ok_or(named)?;
            if let Some(code) = name_problem(&words) {
                return Err(fault(code, PROCEDURE_NAME));
            }
            if STATEMENT_HEADS.contains(&words[0].as_str()) {
                return Err(fault(GCode::G0003, PROCEDURE_NAME));
            }
            if is_reserved_builtin_name(&words) {
                return Err(fault(GCode::G0006, PROCEDURE_NAME_TAKEN));
            }
            Ok((word_key(&words), lower_name(&words)))
        }
    }
}

pub fn adjective_head(r: &Reader<'_, '_>) -> Result<(KindIr, String, String, usize), HeadFault> {
    let n = r.toks.len();
    let form = fault(GCode::G0001, ADJECTIVE_FORM);
    let is = r.tops(1, n, "is").into_iter().next().ok_or(form)?;
    let when = r
        .tops(is + 1, n, "when")
        .into_iter()
        .next()
        .ok_or(fault(GCode::G0001, ADJECTIVE_FORM))?;
    let kind = r.kind(1, is).ok_or_else(|| HeadFault {
        code: GCode::G0005,
        message: not_a_kind(&words_of(&r.toks[1..is])),
    })?;
    let words: Vec<String> = r.toks[is + 1..when]
        .iter()
        .map(|t| t.word().map(str::to_string))
        .collect::<Option<_>>()
        .ok_or(fault(GCode::G0003, ADJECTIVE_WORDS))?;
    if let Some(code) = name_problem(&words) {
        return Err(fault(code, ADJECTIVE_WORDS));
    }
    if words == ["a", "digit"] {
        return Err(fault(GCode::G0003, ADJECTIVE_WORDS));
    }
    Ok((
        kind,
        word_key(&words),
        format!("is_{}", words.join("_")),
        when,
    ))
}

pub fn adjective_ctx<'g>(globals: &'g Globals) -> Ctx<'g> {
    Ctx {
        globals,
        locals: Vec::new(),
        area: Area::Adjective,
    }
}

pub fn proc_info(head: &ProcHead) -> ProcInfo {
    ProcInfo {
        strict: head.strict.clone(),
        arity: head.params.len(),
    }
}
