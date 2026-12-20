mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use common::{cases_dir, written_english};
use pappaya_diag::rules::{ENGLISH, Reference, Registry};
use pappaya_english::GCode;
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

fn chapter() -> String {
    read(&root().join("spec/english-v0.md"))
}

fn expect_files() -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = fs::read_dir(cases_dir())
        .expect("the cases folder")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "expect"))
        .map(|p| {
            let name = p.file_stem().unwrap().to_string_lossy().into_owned();
            (name, read(&p))
        })
        .collect();
    found.sort();
    found
}

fn field<'t>(text: &'t str, key: &str) -> Vec<&'t str> {
    text.lines()
        .filter_map(|line| line.strip_prefix(key))
        .map(str::trim)
        .collect()
}

fn digits(chars: &[char], from: usize) -> usize {
    chars[from..]
        .iter()
        .take_while(|c| c.is_ascii_digit())
        .count()
}

fn rule_heading(line: &str) -> Option<u32> {
    english_number(pappaya_diag::rules::rule_heading(line)?)
}

fn english_number(id: &str) -> Option<u32> {
    id.strip_prefix('E')?.parse().ok()
}

fn english_rule(registry: &Registry, source: &str, text: &str) -> Option<u32> {
    let rule = registry
        .resolve(&Reference {
            source,
            within: Some(ENGLISH),
            text,
        })
        .ok()?;
    (rule.chapter() == ENGLISH)
        .then(|| english_number(rule.id()))
        .flatten()
}

fn item_number(line: &str) -> Option<usize> {
    let chars: Vec<char> = line.chars().collect();
    let n = digits(&chars, 0);
    (n > 0 && line[n..].starts_with(". ")).then(|| line[..n].parse().ok())?
}

fn rules() -> BTreeMap<u32, usize> {
    let mut found = BTreeMap::new();
    let mut current = None;
    for line in chapter().lines() {
        if let Some(rule) = rule_heading(line) {
            found.insert(rule, 0);
            current = Some(rule);
        } else if let (Some(rule), Some(item)) = (current, item_number(line)) {
            let most = found.get_mut(&rule).expect("a rule being read");
            *most = item.max(*most);
        }
    }
    found
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct RuleRef {
    id: String,
    item: Option<usize>,
}

fn rule_refs(text: &str) -> Vec<RuleRef> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    for i in 0..chars.len() {
        let starts_word = i == 0 || !chars[i - 1].is_alphanumeric();
        if chars[i] != 'E' || !starts_word {
            continue;
        }
        let n = digits(&chars, i + 1);
        if n == 0 || n > 2 || chars[i + 1] == '0' {
            continue;
        }
        let id: String = chars[i..i + 1 + n].iter().collect();
        let mut end = i + 1 + n;
        let mut item = None;
        if chars.get(end) == Some(&'.') {
            let m = digits(&chars, end + 1);
            if m > 0 {
                item = Some(chars[end + 1..end + 1 + m].iter().collect::<String>());
                end += 1 + m;
            }
        }
        if chars.get(end).is_some_and(|c| c.is_alphanumeric()) {
            continue;
        }
        found.push(RuleRef {
            id,
            item: item.map(|k| k.parse().expect("digits")),
        });
    }
    found
}

fn codes_in(text: &str) -> BTreeSet<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = BTreeSet::new();
    for i in 0..chars.len() {
        let starts_word = i == 0 || !chars[i - 1].is_alphanumeric();
        if !starts_word || !matches!(chars[i], 'G' | 'E' | 'P' | 'R' | 'S') {
            continue;
        }
        if digits(&chars, i + 1) == 4 && !chars.get(i + 5).is_some_and(|c| c.is_alphanumeric()) {
            found.insert(chars[i..i + 5].iter().collect());
        }
    }
    found
}

fn documents_citing_rules() -> Vec<(String, String)> {
    let mut found = vec![("spec/english-v0.md".to_string(), chapter())];
    for relative in [
        "spec/README.md",
        "spec/english-conformance/README.md",
        "crates/pappaya-english/README.md",
        "crates/pappaya-english/src/README.md",
        "crates/pappaya-english/src/sayback/README.md",
        "crates/pappaya-english/tests/README.md",
        "crates/pappaya-cli/src/README.md",
        "crates/pappaya-cli/tests/README.md",
    ] {
        found.push((relative.to_string(), read(&root().join(relative))));
    }
    for (name, text) in expect_files() {
        found.push((format!("spec/english-conformance/{name}.expect"), text));
    }
    let src = root().join("crates/pappaya-english/src");
    for dir in [src.clone(), src.join("sayback")] {
        for entry in fs::read_dir(&dir)
            .expect("the source folder")
            .filter_map(Result::ok)
        {
            let entry_path = entry.path();
            if entry_path.extension().is_some_and(|x| x == "rs") {
                found.push((entry_path.display().to_string(), read(&entry_path)));
            }
        }
    }
    found
}

#[test]
fn the_chapter_numbers_its_rules_e1_to_e16() {
    let numbers: Vec<u32> = rules().keys().copied().collect();
    assert_eq!(numbers, (1..=16).collect::<Vec<u32>>());
}

#[test]
fn every_rule_cited_in_the_chapter_cases_readmes_and_code_exists() {
    let rules = rules();
    let registry = Registry::shipped();
    let mut problems = Vec::new();
    for (name, text) in documents_citing_rules() {
        for cited in rule_refs(&text) {
            let resolved = english_rule(&registry, &name, &cited.id);
            let fits = match (resolved.and_then(|rule| rules.get(&rule)), cited.item) {
                (None, _) => false,
                (Some(_), None) => true,
                (Some(most), Some(item)) => item >= 1 && item <= *most,
            };
            if !fits {
                let item = cited.item.map(|k| format!(".{k}")).unwrap_or_default();
                problems.push(format!(
                    "{name} cites {}{item}, which the chapter does not have",
                    cited.id
                ));
            }
        }
    }
    problems.sort();
    problems.dedup();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_rule_has_a_case_and_every_case_cites_a_rule() {
    let rules: BTreeSet<u32> = rules().keys().copied().collect();
    let registry = Registry::shipped();
    let mut cited = BTreeSet::new();
    let mut problems = Vec::new();
    for (name, text) in expect_files() {
        let lines = field(&text, "rule:");
        if lines.len() != 1 {
            problems.push(format!(
                "{name}.expect has {} rule lines, not 1",
                lines.len()
            ));
        }
        for line in lines {
            match english_rule(&registry, &name, line) {
                Some(rule) if rules.contains(&rule) => {
                    cited.insert(rule);
                }
                _ => problems.push(format!(
                    "{name}.expect cites {line}, not a rule of the chapter"
                )),
            }
        }
    }
    for rule in rules.difference(&cited) {
        problems.push(format!("no case cites E{rule}"));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn refusal_table() -> Vec<(String, String, String)> {
    let text = chapter();
    let start = text
        .find("## Refusal codes")
        .expect("the refusal codes section");
    text[start..]
        .lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            match cells.as_slice() {
                ["", code, rule, meaning, ""] if code.starts_with('G') => {
                    Some((code.to_string(), rule.to_string(), meaning.to_string()))
                }
                _ => None,
            }
        })
        .collect()
}

#[test]
fn the_refusal_code_table_is_the_codes_the_reader_has() {
    let in_code: Vec<(String, String, String)> = GCode::ALL
        .iter()
        .map(|g| {
            (
                g.id().to_string(),
                g.rule().to_string(),
                g.meaning().to_string(),
            )
        })
        .collect();
    assert_eq!(refusal_table(), in_code);
}

#[test]
fn every_g_code_the_chapter_names_is_in_its_table() {
    let table: BTreeSet<String> = refusal_table()
        .into_iter()
        .map(|(code, _, _)| code)
        .collect();
    let named: BTreeSet<String> = codes_in(&chapter())
        .into_iter()
        .filter(|code| code.starts_with('G'))
        .collect();
    assert_eq!(named, table);
}

fn refused_codes() -> BTreeMap<String, Vec<String>> {
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, text) in expect_files() {
        if field(&text, "expect:") != ["refuse"] {
            continue;
        }
        for diagnostic in field(&text, "diagnostic:") {
            let code: String = diagnostic.chars().take(5).collect();
            found.entry(code).or_default().push(name.clone());
        }
    }
    found
}

#[test]
fn every_code_the_chapter_names_has_a_refuse_case() {
    let refused = refused_codes();
    let missing: Vec<String> = codes_in(&chapter())
        .into_iter()
        .filter(|code| !refused.contains_key(code))
        .collect();
    assert!(
        missing.is_empty(),
        "the chapter names codes no refuse case shows: {}",
        missing.join(", ")
    );
}

#[test]
fn every_code_a_refuse_case_shows_is_specified() {
    let english: BTreeSet<String> = refusal_table()
        .into_iter()
        .map(|(code, _, _)| code)
        .collect();
    let core = codes_in(&read(&root().join("spec/pappaya-v0.md")));
    let unspecified: Vec<String> = refused_codes()
        .into_iter()
        .filter(|(code, _)| !english.contains(code) && !core.contains(code))
        .map(|(code, cases)| format!("{code} in {}", cases.join(", ")))
        .collect();
    assert!(
        unspecified.is_empty(),
        "codes in refuse cases that neither chapter names: {}",
        unspecified.join("; ")
    );
}

const E15_HEADING: &str = "E15 Diagnostics.";
const REFUSAL_CAP: usize = 50;
const RETIRED_E15: [&str; 4] = [
    "Only the first refusal of a program is reported",
    "Reporting more than one refusal comes in a later version.",
    "proposes no sentence to write and no fix",
    "only the first refusal is reported",
];

#[derive(Debug, Default)]
struct RuleItems {
    items: Vec<String>,
    hidden: Vec<String>,
}

fn rendered_rule_items(text: &str, heading: &str) -> RuleItems {
    let mut found = RuleItems::default();
    let mut paragraph: Option<String> = None;
    let mut headed = false;
    let mut depth = 0usize;
    let mut done = false;
    let mut in_code = false;
    for event in Parser::new_ext(text, Options::ENABLE_TABLES) {
        if done {
            break;
        }
        let listing = headed && depth > 0;
        match event {
            Event::Start(Tag::Paragraph) if depth == 0 => paragraph = Some(String::new()),
            Event::End(TagEnd::Paragraph) if depth == 0 => {
                headed = paragraph
                    .take()
                    .is_some_and(|shown| shown.trim() == heading);
            }
            Event::Start(Tag::List(_)) if headed => depth += 1,
            Event::End(TagEnd::List(_)) if listing => {
                depth -= 1;
                done = depth == 0;
            }
            Event::Start(Tag::Item) if listing && depth == 1 => found.items.push(String::new()),
            Event::Start(Tag::CodeBlock(_)) => in_code = true,
            Event::End(TagEnd::CodeBlock) => in_code = false,
            Event::Html(html) | Event::InlineHtml(html) if listing => {
                found.hidden.push(html.to_string())
            }
            Event::Text(words) if !in_code => shown_in(&mut found, &mut paragraph, listing, &words),
            Event::Code(code) => {
                shown_in(&mut found, &mut paragraph, listing, &format!("`{code}`"))
            }
            Event::SoftBreak | Event::HardBreak => {
                shown_in(&mut found, &mut paragraph, listing, " ")
            }
            _ => {}
        }
    }
    found
}

fn shown_in(found: &mut RuleItems, paragraph: &mut Option<String>, listing: bool, words: &str) {
    if listing {
        if let Some(item) = found.items.last_mut() {
            item.push_str(words);
        }
    } else if let Some(open) = paragraph.as_mut() {
        open.push_str(words);
    }
}

fn e15_says() -> Vec<(usize, String)> {
    let stop = format!("reading stopped after {REFUSAL_CAP} refusals");
    let said = |item: usize, phrase: &str| (item, phrase.to_string());
    vec![
        said(
            1,
            "(its heading, the file name in it included, its message, each shape, each reading and its fix)",
        ),
        said(
            2,
            "with its core code and rule, such as `E0105 (R7)`. The one exception to 1: its heading on standard error shows `E15` in their place, `E15 at main.pap, sentence 3 (main.pap:3:1): Add the number written in line to the total.`, while `check --json` and the versioned format keep them.",
        ),
        said(
            3,
            "and last the core's diagnostics (2) in the mapped program, only when no stage before them refused anything.",
        ),
        said(
            3,
            "Each other stage reads only what the stages before it did not refuse.",
        ),
        said(
            3,
            "The first refusal is the first in reading order of the earliest stage that refused anything: by file, then line, then column; `check`, `run` and `build` choose the same one.",
        ),
        said(
            3,
            "The other refusals follow in reading order, those of one sentence by column.",
        ),
        said(
            3,
            "A refused sentence defines nothing, and from the stage that refuses it on, the steps it owns are not read; a refusal an earlier stage found in them stays.",
        ),
        said(
            3,
            "so a use of a name a refused sentence would have made is not reported, even one written above that sentence; nor is an Otherwise that would have belonged to a refused if.",
        ),
        (
            3,
            format!(
                "Reading stops at the program's {REFUSAL_CAP}th refusal, its files counted together whether it is one file or a folder, and one last line then says so: `{stop}`."
            ),
        ),
        said(3, "The status stays 3."),
        said(
            3,
            "Each sentence a limit refuses (`P0008`, `G0010` or `G0011`) counts as one: the limits bound a sentence, the cap a program.",
        ),
        said(
            3,
            "Standard error shows the whole list, then that line when the cap stopped the reading; the versioned format gives each refusal as one object in this order, and `check --json` the first alone.",
        ),
        said(
            4,
            "and tells the writer nothing to do, except that a refusal of an unknown name whose fix puts a near name in its place asks whether that name was meant. A core diagnostic's message is put into those words too. A sentence that works is shown only on a refusal's last line, `= fix: S`, where S is one sentence that, in the refused sentence's place, is read with no refusal, written on one line as 1 writes a sentence; the versioned format gives it as the refusal's fix.",
        ),
    ]
}

fn e15_problems(text: &str) -> Vec<String> {
    let rendered = rendered_rule_items(text, E15_HEADING);
    let mut problems: Vec<String> = rendered
        .hidden
        .iter()
        .map(|html| format!("E15 holds HTML, which hides its words: {html}"))
        .collect();
    for (item, phrase) in e15_says() {
        let shown = rendered.items.get(item - 1);
        if !shown.is_some_and(|line| line.contains(&phrase)) {
            problems.push(format!("E15.{item} does not show {phrase:?}"));
        }
    }
    problems.extend(
        RETIRED_E15
            .iter()
            .filter(|retired| text.contains(*retired))
            .map(|retired| format!("the chapter still says {retired:?}")),
    );
    problems
}

#[test]
fn e15_lists_every_refusal_in_order_up_to_the_cap_with_a_fix_line() {
    assert_eq!(e15_problems(&chapter()), Vec::<String>::new());
}

#[test]
fn e15_words_hidden_from_the_reader_are_not_found() {
    let text = chapter();
    let items = rendered_rule_items(&text, E15_HEADING).items;
    assert_eq!(items.len(), 5);
    let third = text
        .lines()
        .find(|line| line.starts_with("3. The reader works in stages"))
        .expect("E15.3's line");
    let cap = "Reading stops at the program's";
    let hidden = [
        (
            "a tilde fence",
            text.replacen(third, &format!("~~~\n{third}\n~~~"), 1),
        ),
        (
            "a backtick fence",
            text.replacen(third, &format!("```\n{third}\n```"), 1),
        ),
        (
            "an HTML comment",
            text.replacen(cap, &format!("<!-- {cap} -->"), 1),
        ),
    ];
    for (name, mutant) in hidden {
        assert_ne!(mutant, text, "{name} changed nothing");
        assert!(!e15_problems(&mutant).is_empty(), "E15 in {name} passed");
    }
}

#[test]
fn the_scanners_find_what_they_should() {
    assert_eq!(rule_heading("**E14 Mapping to the core.** x"), Some(14));
    assert_eq!(rule_heading("**E16** This program"), Some(16));
    assert_eq!(rule_heading("**Exact**"), None);
    assert_eq!(item_number("12. **Made-up names**"), Some(12));
    assert_eq!(item_number("2026. year"), Some(2026));
    assert_eq!(item_number("1.1. Let"), None);
    let refs = rule_refs("see E14.5, (E3) and E0100, NOTE7 or E12.");
    assert_eq!(
        refs,
        vec![
            RuleRef {
                id: "E14".to_string(),
                item: Some(5)
            },
            RuleRef {
                id: "E3".to_string(),
                item: None
            },
            RuleRef {
                id: "E12".to_string(),
                item: None
            },
        ]
    );
    let codes: Vec<String> = codes_in("G0001 (E11), E0100 (R1), P0008 and XG0002")
        .into_iter()
        .collect();
    assert_eq!(codes, ["E0100", "G0001", "P0008"]);
}

struct CaseLines {
    strict: bool,
    written: Vec<String>,
    said: Vec<String>,
}

struct Corpus {
    accepted: Vec<CaseLines>,
    refused: Vec<CaseLines>,
}

fn english_of(name: &str, text: &str) -> Vec<pappaya_english::SourceFile> {
    written_english(name).unwrap_or_else(|| {
        let says: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("says:"))
            .map(|l| l.strip_prefix(' ').unwrap_or(l))
            .collect();
        vec![pappaya_english::SourceFile {
            name: format!("{name}.pap"),
            text: says.join("\n") + "\n",
        }]
    })
}

fn corpus() -> Corpus {
    let mut corpus = Corpus {
        accepted: Vec::new(),
        refused: Vec::new(),
    };
    for (name, text) in expect_files() {
        let strict = written_english(&name).is_none();
        let files = english_of(&name, &text);
        let written: Vec<String> = files
            .iter()
            .flat_map(|f| f.text.lines().map(str::to_string).collect::<Vec<_>>())
            .collect();
        if field(&text, "expect:") == ["accept"] {
            let mapped = pappaya_english::read(&files)
                .unwrap_or_else(|_| panic!("the accept case {name} reads"));
            corpus.accepted.push(CaseLines {
                strict,
                written,
                said: pappaya_english::say_back(&mapped),
            });
        } else {
            corpus.refused.push(CaseLines {
                strict,
                written,
                said: Vec::new(),
            });
        }
    }
    corpus
}

fn writes(case: &CaseLines, snippet: &str) -> bool {
    case.written
        .iter()
        .any(|line| fits(snippet, &outside_text(line, snippet)))
}

fn says(case: &CaseLines, snippet: &str) -> bool {
    case.said
        .iter()
        .any(|line| fits(snippet, &outside_text(line, snippet)))
}

fn outside_text(line: &str, snippet: &str) -> String {
    if snippet.contains(['"', '\\']) {
        return line.to_string();
    }
    let mut out = String::new();
    let mut inside = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (c, inside) {
            ('"', _) => {
                inside = !inside;
                out.push(c);
            }
            ('\\', true) => {
                chars.next();
            }
            (_, true) => {}
            _ => out.push(c),
        }
    }
    out
}

#[derive(Debug, PartialEq)]
enum Piece {
    Text(String),
    Any,
}

fn is_placeholder(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase()) && chars.all(|c| c.is_ascii_digit())
}

fn pattern(snippet: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut text = String::new();
    let chars: Vec<char> = snippet.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let starts_word = i == 0 || !chars[i - 1].is_alphanumeric();
        let end = chars[i..]
            .iter()
            .position(|c| !c.is_alphanumeric())
            .map_or(chars.len(), |n| i + n);
        let word: String = chars[i..end].iter().collect();
        if chars[i] == '…' || (starts_word && end > i && is_placeholder(&word)) {
            if !text.is_empty() {
                pieces.push(Piece::Text(std::mem::take(&mut text)));
            }
            pieces.push(Piece::Any);
            i = if chars[i] == '…' { i + 1 } else { end };
        } else {
            text.extend(chars[i].to_lowercase());
            i += 1;
        }
    }
    if !text.is_empty() {
        pieces.push(Piece::Text(text));
    }
    pieces
}

fn fits_at(pieces: &[Piece], line: &[char], at: usize) -> bool {
    match pieces {
        [] => {
            at == 0
                || at == line.len()
                || !line[at].is_alphanumeric()
                || !line[at - 1].is_alphanumeric()
        }
        [Piece::Text(text), rest @ ..] => {
            let want: Vec<char> = text.chars().collect();
            line.len() >= at + want.len()
                && line[at..at + want.len()] == want[..]
                && fits_at(rest, line, at + want.len())
        }
        [Piece::Any, rest @ ..] => (at + 1..=line.len()).any(|next| fits_at(rest, line, next)),
    }
}

fn fits(snippet: &str, line: &str) -> bool {
    let pieces = pattern(snippet);
    let line: Vec<char> = line.to_lowercase().chars().collect();
    (0..=line.len())
        .filter(|&at| {
            at == 0
                || at == line.len()
                || !line[at - 1].is_alphanumeric()
                || !line[at].is_alphanumeric()
        })
        .any(|at| fits_at(&pieces, &line, at))
}

fn snippets(cell: &str) -> Vec<(String, bool)> {
    let parts: Vec<&str> = cell.split('`').collect();
    parts
        .iter()
        .enumerate()
        .skip(1)
        .step_by(2)
        .map(|(k, s)| (s.to_string(), parts[k - 1].trim_end().ends_with(" for")))
        .collect()
}

struct FormRow {
    form: String,
    examples: Vec<String>,
    said_as_written: bool,
    said: Vec<(String, Option<String>)>,
}

fn form_rows() -> Result<Vec<FormRow>, String> {
    read(&root().join("spec/english-forms.md"))
        .lines()
        .filter(|line| line.starts_with('|'))
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let ["", form, example, said_cell, ""] = cells.as_slice() else {
                return Some(Err(format!(
                    "a row of the forms list has no three cells: {line}"
                )));
            };
            if *form == "Form" || *form == "Kind" || *form == "Term" || form.starts_with("---") {
                return None;
            }
            if said_cell.is_empty() {
                return Some(Err(format!(
                    "a row of the forms list says nothing in its said-back cell: write — or how it is said back: {line}"
                )));
            }
            let mut said: Vec<(String, Option<String>)> = Vec::new();
            for (snippet, written) in snippets(said_cell) {
                match (written, said.last_mut()) {
                    (true, Some((_, input @ None))) => *input = Some(snippet),
                    _ => said.push((snippet, None)),
                }
            }
            Some(Ok(FormRow {
                form: form.to_string(),
                examples: snippets(example).into_iter().map(|(s, _)| s).collect(),
                said_as_written: *said_cell == "—",
                said,
            }))
        })
        .collect()
}

#[test]
fn every_form_in_the_list_is_read_and_said_back() {
    let corpus = corpus();
    let mut problems = Vec::new();
    let mut checked = 0;
    let rows = form_rows().unwrap_or_else(|problem| panic!("{problem}"));
    assert_eq!(rows.len(), FORM_ROWS, "the forms list's rows");
    for row in rows {
        if row.examples.is_empty() {
            problems.push(format!("`{}`: the row gives no example", row.form));
        }
        let refused_row = row.form == "not terms";
        let cases = if refused_row {
            &corpus.refused
        } else {
            &corpus.accepted
        };
        for example in &row.examples {
            checked += 1;
            if !cases.iter().any(|case| writes(case, example)) {
                let kind = if refused_row { "refuse" } else { "accept" };
                problems.push(format!("{}: no {kind} case writes `{example}`", row.form));
            }
            if row.said_as_written
                && !cases
                    .iter()
                    .any(|case| writes(case, example) && says(case, example))
            {
                problems.push(format!(
                    "{}: no accept case writes `{example}` and says it back as written",
                    row.form
                ));
            }
        }
        for (said, input) in &row.said {
            checked += 1;
            let paired = cases.iter().any(|case| {
                says(case, said)
                    && match input {
                        Some(written) => writes(case, written),
                        None => {
                            case.strict || row.examples.iter().any(|example| writes(case, example))
                        }
                    }
            });
            if !paired {
                problems.push(match input {
                    Some(written) => format!(
                        "{}: no accept case writes `{written}` and says back `{said}`",
                        row.form
                    ),
                    None => format!(
                        "{}: no accept case written in strict code, or writing one of the row's examples, says back `{said}`",
                        row.form
                    ),
                });
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{} of the forms list's {checked} checks fail:\n{}",
        problems.len(),
        problems.join("\n")
    );
    assert_eq!(checked, FORM_CHECKS, "the forms list's checks");
}

const FORM_ROWS: usize = 61;
const FORM_CHECKS: usize = 193;

fn form_programs() -> Vec<String> {
    let forms = read(&root().join("spec/english-forms.md"));
    let mut programs = Vec::new();
    let mut current = None;
    for event in Parser::new_ext(&forms, Options::ENABLE_TABLES) {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(lang))) if lang.as_ref() == "pap" => {
                current = Some(String::new());
            }
            Event::Text(text) => {
                if let Some(program) = &mut current {
                    program.push_str(&text);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some(program) = current.take() {
                    programs.push(program);
                }
            }
            _ => {}
        }
    }
    programs
}

fn explain_example(text: &str) -> Vec<String> {
    let file = pappaya_english::SourceFile {
        name: "main.pap".to_string(),
        text: text.to_string(),
    };
    let checked = pappaya_english::check(&[file])
        .unwrap_or_else(|error| panic!("the example must check: {text}\n{}", error.kind.id()));
    let [file] = checked.said_back().try_into().expect("one example file");
    file.lines
}

#[test]
fn the_forms_guide_shows_the_four_near_forms_and_when_a_procedure_wins() {
    let programs = form_programs();
    let [source, explained, call] = programs.as_slice() else {
        panic!("expected a program, its explanation and a procedure example");
    };
    for phrase in [
        "Increase the total by",
        "greater than",
        "print",
        "Show total.",
    ] {
        assert!(source.contains(phrase), "missing {phrase:?} in {source}");
    }
    let expected: Vec<_> = explained.lines().collect();
    assert_eq!(explain_example(source), expected);
    assert_eq!(explain_example(explained), expected);

    let case = "e11-a-procedure-call-wins-over-show";
    assert_eq!(call, &read(&cases_dir().join(format!("{case}.pap"))));
    let spec = read(&cases_dir().join(format!("{case}.expect")));
    assert_eq!(explain_example(call), field(&spec, "says:"));
}

#[test]
fn a_form_pattern_reads_placeholders_as_any_words() {
    assert!(fits("A plus B", "Let the x be the y plus 2."));
    assert!(fits(
        "If C, S; otherwise, S2.",
        "If the x is 1, say 1; otherwise, say 2."
    ));
    assert!(fits(
        "Work out the outcome of P using ….",
        "Work out the outcome of check using 5."
    ));
    assert!(!fits("A plus B", "Let the x be 2 minus 1."));
    assert!(fits("'Size.Small'", "Say 'Size.Small'."));
    assert_eq!(pattern("V1 and V2").len(), 3);
}

#[test]
fn a_form_is_not_found_inside_a_text() {
    assert!(!writes(
        &CaseLines {
            strict: false,
            written: vec!["Say \"1 plus 2\".".to_string()],
            said: Vec::new(),
        },
        "A plus B"
    ));
    assert_eq!(
        outside_text(r#"Say "a \" plus" plus 2."#, "A plus B"),
        r#"Say "" plus 2."#
    );
    assert_eq!(outside_text("Say \"a\\nb\".", "\\n"), "Say \"a\\nb\".");
}

#[test]
fn a_form_fits_whole_words_only() {
    assert!(fits(
        "list of numbers",
        "Let the xs (list of numbers) be an empty list."
    ));
    assert!(fits(
        "the number of items in L",
        "Say the number of items in the codes."
    ));
    assert!(!fits(
        "list of texts",
        "Let the xs (playlist of texts) be an empty list."
    ));
    assert!(!fits("a 5", "Say a 50."));
}
