mod command;
mod common;
mod legacy_json;
mod refused_programs;
mod root;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use common::{Scratch, text};
use legacy_json::{ENGLISH_TWICE_JSON, STRICT_JSON};
use pappaya_cli::conformance::run_suite;
use pappaya_diag::Code;
use pappaya_diag::rules::{
    CORE, EFFECTS, ENGLISH, Reference, Registry, RuleId, Unresolved, Why, rule_heading,
};
use pappaya_english::GCode;
use refused_programs::{ENGLISH_TWICE, STRICT_PROGRAM};
use regex::Regex;
use root::repo_root;

const CORE_CHAPTER: &str = "spec/pappaya-v0.md";
const ENGLISH_CHAPTER: &str = "spec/english-v0.md";

const STRICT_UNPARSED: &str = "function main() {\n    let x = ;\n}\n";
const ENGLISH_UNCOVERED: &str = "Let n be 1.\nDepending on n:\n1. If it is 1, say \"one\".\n";

const STRICT_UNPARSED_JSON: &str = concat!(
    r#"{"diagnostics":[{"code":"P0001","message":"expected a value, found `;`","rule":"S2","span":{"col":13,"end_col":14,"end_line":2,"line":2}}]}"#,
    "\n"
);
const STRICT_TEXT: &str = "\
program.papx:3:5: E0200 (R4) `x` is declared with `let` and cannot change; declare it with `var`
  |
3 |     x = 2;
  |     ^
  = fix: declare `x` with `var`

program.papx:4:8: E0111 (R8) a condition must be a Bool, found Int
  |
4 |     if 1 {
  |        ^

";
const ENGLISH_UNCOVERED_JSON: &str = concat!(
    r#"{"refusals":[{"chapter":null,"code":"E0105","col":1,"file":"main.pap","heading":"E0105 (R7) at main.pap, sentence 2 (main.pap:2:1): Depending on n:","#,
    r#""line":2,"message":"a depending on a number has no case for the values no other case names","rule":"R7","sentence":"Depending on n:","shapes":[]}]}"#,
    "\n"
);
const ENGLISH_TWICE_TEXT: &str = "\
G0006 (E4) at main.pap, sentence 3 (main.pap:4:1): To greet:
  this name is already defined

";
const ENGLISH_NEAR_NAME: &str = "Let the total be 5.\nSay the totl.\n";
const ENGLISH_NEAR_NAME_JSON: &str = concat!(
    r#"{"refusals":[{"chapter":null,"code":"G0005","col":1,"file":"main.pap","heading":"G0005 (E4) at main.pap, sentence 2 (main.pap:2:1): Say the totl.","line":2,"#,
    r#""message":"nothing named `the totl` exists here: a name is made in an earlier sentence","rule":"E4","sentence":"Say the totl.","shapes":[]}]}"#,
    "\n"
);
const ENGLISH_RESERVED: &str = "Let the result be 5.\n";
const ENGLISH_RESERVED_JSON: &str = concat!(
    r#"{"refusals":[{"chapter":null,"code":"G0003","col":1,"file":"main.pap","heading":"G0003 (E5) at main.pap, sentence 1 (main.pap:1:1): Let the result be 5.","line":1,"#,
    r#""message":"`the result` cannot name something new: a new name is \"the\" and words, none of them a reserved word, a number or a limit word","rule":"E5","sentence":"Let the result be 5.","shapes":[]}]}"#,
    "\n"
);
const ENGLISH_KELVIN: &str = "Let the \u{212a}elvin be 1.\n";
const ENGLISH_KELVIN_JSON: &str = concat!(
    r#"{"refusals":[{"chapter":null,"code":"G0003","col":1,"file":"main.pap","heading":"G0003 (E5) at main.pap, sentence 1 (main.pap:1:1): Let the "#,
    "\u{212a}",
    r#"elvin be 1.","line":1,"message":"`the "#,
    "\u{212a}",
    r#" elvin` cannot name something new: a new name is \"the\" and words, none of them a reserved word, a number or a limit word","rule":"E5","sentence":"Let the "#,
    "\u{212a}",
    r#"elvin be 1.","shapes":[]}]}"#,
    "\n"
);
const ENGLISH_CURLY: &str = "Say \u{201c}hi.  there\u{201d}.\n";
const ENGLISH_CURLY_JSON: &str = concat!(
    r#"{"refusals":[{"chapter":null,"code":"G0003","col":1,"file":"main.pap","heading":"G0003 (E5) at main.pap, sentence 1 (main.pap:1:1): Say “hi.","line":1,"#,
    r#""message":"`“ hi` does not read as one value","rule":"E5","sentence":"Say “hi.","shapes":[]}]}"#,
    "\n"
);
const ENGLISH_UNDERSCORE: &str = "Let word_count be 5.\n";
const ENGLISH_UNDERSCORE_JSON: &str = concat!(
    r#"{"refusals":[{"chapter":null,"code":"G0003","col":1,"file":"main.pap","heading":"G0003 (E5) at main.pap, sentence 1 (main.pap:1:1): Let word_count be 5.","line":1,"#,
    r#""message":"`word_count` is not a word exact English reads: a word is a letter from a to z followed by letters and digits, and a name of other characters is quoted","rule":"E5","sentence":"Let word_count be 5.","shapes":[]}]}"#,
    "\n"
);
const ENGLISH_UNCOVERED_TEXT: &str = "\
E15 at main.pap, sentence 2 (main.pap:2:1): Depending on n:
  a depending on a number has no case for the values no other case names

";

const CORE_CODE_TABLE: [(&str, &str, &str); 42] = [
    ("P0001", "S2", "unexpected token"),
    ("P0002", "S1", "unterminated string"),
    ("P0003", "S1", "unknown character"),
    ("P0004", "S1", "reserved word used as a name"),
    ("P0006", "S1", "number out of range"),
    ("P0007", "S1", "reserved for the effects chapter"),
    ("P0008", "S3", "nested too deeply"),
    ("P0009", "S1", "Pappaya has no comments"),
    ("E0100", "R1", "type mismatch"),
    ("E0101", "R3", "unknown name"),
    ("E0102", "R3", "unknown function"),
    ("E0103", "R1", "wrong number of arguments"),
    ("E0104", "R1", "unknown field"),
    ("E0105", "R7", "match does not cover every case"),
    ("E0106", "R1", "unknown type"),
    ("E0108", "R7", "unknown option"),
    ("E0109", "R7", "wrong number of option values"),
    (
        "E0110",
        "R1",
        "record literal fields do not match the record",
    ),
    ("E0111", "R8", "condition is not Bool"),
    ("E0112", "R3", "cannot infer type; add a type"),
    ("E0113", "R11", "duplicate definition"),
    ("E0115", "R8", "for loop needs a List"),
    ("E0116", "R1", "bad index"),
    ("E0118", "R7", "pattern does not fit the value"),
    ("E0119", "R9", "function may end without returning a value"),
    (
        "E0121",
        "R17",
        "main is missing or takes parameters the host cannot give",
    ),
    (
        "E0122",
        "R18",
        "handle used outside a parameter, or an argument that is not a name",
    ),
    (
        "E0123",
        "R18",
        "mode word on a handle, or on main's `List[String]` argument",
    ),
    ("E0124", "R18", "main asks for the same input twice"),
    ("E0200", "R4", "assignment to an immutable value"),
    ("E0201", "R6", "exclusivity violation"),
    ("E0202", "R5", "missing argument mode marker"),
    ("E0203", "R5", "use after sink"),
    (
        "E0204",
        "R10",
        "try used outside a matching Result function",
    ),
    ("E0206", "R5", "inout argument is not a mutable place"),
    (
        "E0207",
        "R5",
        "argument mode marker does not match the parameter",
    ),
    ("E0401", "R11", "global mutable state is not allowed"),
    ("R0001", "R1", "integer overflow"),
    ("R0002", "R15", "index out of range"),
    ("R0003", "R15", "division by zero"),
    ("R0004", "R17", "call depth over 10,000"),
    ("R0005", "R18", "output could not be written"),
];

const ENGLISH_CODE_TABLE: [(&str, &str, &str); 10] = [
    ("G0001", "E11", "no form fits the sentence"),
    ("G0002", "E11", "the sentence has two meanings"),
    ("G0003", "E5", "a term or word is not valid in its slot"),
    (
        "G0004",
        "E4",
        "a number or limit word inside a name or free words",
    ),
    ("G0005", "E4", "unknown name"),
    ("G0006", "E4", "a name or definition given twice"),
    ("G0007", "E3", "a sentence out of place"),
    (
        "G0009",
        "E5",
        "a value of the wrong kind that the mapping would hide",
    ),
    (
        "G0010",
        "E15",
        "more operators in one value than the reader reads",
    ),
    (
        "G0011",
        "E15",
        "more reading steps for one sentence than the reader takes",
    ),
];

fn read(relative: &str) -> String {
    let file = repo_root().join(relative);
    fs::read_to_string(&file).unwrap_or_else(|e| panic!("cannot read {}: {e}", file.display()))
}

fn chapters() -> Vec<(&'static str, String)> {
    vec![(CORE, read(CORE_CHAPTER)), (ENGLISH, read(ENGLISH_CHAPTER))]
}

fn chapter_text<'c>(chapters: &'c [(&'static str, String)], name: &str) -> &'c str {
    chapters
        .iter()
        .find(|(chapter, _)| *chapter == name)
        .map(|(_, text)| text.as_str())
        .unwrap_or_else(|| panic!("no chapter named {name}"))
}

fn code_table(text: &str) -> Vec<(String, String, String)> {
    text.lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            match cells.as_slice() {
                ["", code, rule, meaning, ""]
                    if code.len() == 5 && code[1..].chars().all(|c| c.is_ascii_digit()) =>
                {
                    Some((code.to_string(), rule.to_string(), meaning.to_string()))
                }
                _ => None,
            }
        })
        .collect()
}

fn expect_files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)
            .expect("a case folder")
            .map(Result::unwrap)
        {
            let entry_path = entry.path();
            if entry_path.is_dir() {
                pending.push(entry_path);
            } else if entry_path.extension().is_some_and(|x| x == "expect") {
                found.push(entry_path);
            }
        }
    }
    found.sort();
    found
}

struct Cited {
    source: String,
    within: Option<&'static str>,
    text: String,
}

impl Cited {
    fn new(source: impl Into<String>, within: &'static str, text: impl Into<String>) -> Cited {
        Cited {
            source: source.into(),
            within: Some(within),
            text: text.into(),
        }
    }
}

fn headings(chapters: &[(&'static str, String)]) -> Vec<Cited> {
    chapters
        .iter()
        .flat_map(|(chapter, text)| {
            text.lines()
                .filter_map(rule_heading)
                .map(|id| Cited::new(format!("the {chapter} chapter's heading"), chapter, id))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn producer_rules() -> Vec<Cited> {
    let core = Code::ALL
        .iter()
        .map(|code| Cited::new(format!("Code::rule of {code}"), CORE, code.rule()));
    let english = GCode::ALL.iter().map(|code| {
        Cited::new(
            format!("GCode::rule of {}", code.id()),
            ENGLISH,
            code.rule(),
        )
    });
    core.chain(english).collect()
}

fn table_rules(chapters: &[(&'static str, String)]) -> Vec<Cited> {
    chapters
        .iter()
        .flat_map(|(chapter, text)| {
            code_table(text)
                .into_iter()
                .map(|(code, rule, _)| {
                    Cited::new(
                        format!("the {chapter} code table's row {code}"),
                        chapter,
                        rule,
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn conformance_rules() -> (Vec<Cited>, Vec<String>) {
    let root = repo_root();
    let mut cited = Vec::new();
    let mut problems = Vec::new();
    for (folder, chapter) in [
        (root.join("conformance"), CORE),
        (root.join("spec/english-conformance"), ENGLISH),
    ] {
        for file in expect_files(&folder) {
            let source = file
                .strip_prefix(&root)
                .unwrap_or(&file)
                .display()
                .to_string();
            let text = fs::read_to_string(&file).expect("an expect file");
            let rules: Vec<&str> = text
                .lines()
                .filter_map(|line| line.strip_prefix("rule:"))
                .map(str::trim)
                .collect();
            match rules.as_slice() {
                [rule] => cited.push(Cited::new(source, chapter, *rule)),
                _ => problems.push(format!("{source} has {} rule lines, not 1", rules.len())),
            }
        }
    }
    (cited, problems)
}

fn code_and_rule() -> Regex {
    Regex::new(r"\b([PEGR][0-9]{4}) \(([^()\s]*)\)").expect("a pattern")
}

fn text_form_rules(source: &str, within: &'static str, text: &str) -> Vec<(String, Cited)> {
    code_and_rule()
        .captures_iter(text)
        .map(|found| {
            (
                found[1].to_string(),
                Cited::new(source, within, found[2].to_string()),
            )
        })
        .collect()
}

fn json_rules(source: &str, within: &'static str, json: &str, list: &str) -> Vec<Cited> {
    let document: serde_json::Value = serde_json::from_str(json).expect("check --json prints JSON");
    document[list]
        .as_array()
        .expect("a list of problems")
        .iter()
        .map(|problem| {
            Cited::new(
                source,
                within,
                problem["rule"].as_str().expect("a rule field"),
            )
        })
        .collect()
}

fn checked(file: &str, program: &str, json: bool) -> Output {
    let scratch = Scratch::new();
    scratch.file(file, program);
    let mut args = vec!["check"];
    if json {
        args.push("--json");
    }
    args.push(file);
    command::pappaya()
        .args(&args)
        .current_dir(scratch.dir())
        .output()
        .expect("pappaya runs")
}

fn resolves_to_one_heading(
    registry: &Registry,
    chapters: &[(&'static str, String)],
    cited: &Cited,
) -> Result<RuleId, String> {
    let rule = registry
        .resolve(&Reference {
            source: &cited.source,
            within: cited.within,
            text: &cited.text,
        })
        .map_err(|refused| refused.to_string())?;
    let spec = chapter_text(chapters, rule.chapter());
    let count = spec
        .lines()
        .filter(|line| rule_heading(line) == Some(rule.id()))
        .count();
    if count == 1 {
        Ok(rule)
    } else {
        Err(format!(
            "{}: `{}` resolves to {rule}, which has {count} headings, not 1",
            cited.source, cited.text
        ))
    }
}

fn all_resolve(cited: &[Cited]) {
    let chapters = chapters();
    let registry = Registry::shipped();
    let problems: Vec<String> = cited
        .iter()
        .filter_map(|one| resolves_to_one_heading(&registry, &chapters, one).err())
        .collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn refusal(registry: &Registry, source: &str, within: Option<&str>, text: &str) -> Unresolved {
    match registry.resolve(&Reference {
        source,
        within,
        text,
    }) {
        Ok(rule) => panic!("{source}: `{text}` resolved to {rule}, but it must be refused"),
        Err(refused) => refused,
    }
}

fn names(rules: &[RuleId]) -> Vec<String> {
    rules.iter().map(RuleId::to_string).collect()
}

fn read_registry(chapters: &[(&str, &str)]) -> Registry {
    Registry::read(chapters).unwrap_or_else(|duplicate| panic!("{duplicate}"))
}

fn core_with(change: impl Fn(&str) -> String) -> (Scratch, PathBuf) {
    let scratch = Scratch::new();
    let spec = scratch.file("pappaya-v0.md", &change(&read(CORE_CHAPTER)));
    (scratch, spec)
}

fn says_source_and_id(message: &str, source: &str, id: &str) {
    assert!(
        message.contains(source) && message.contains(&format!("`{id}`")),
        "the refusal must name the source {source} and the id `{id}`: {message}"
    );
}

#[test]
fn the_registry_lists_every_rule_as_chapter_and_id() {
    let registry = Registry::shipped();
    let listed: Vec<String> = registry.rules().iter().map(RuleId::to_string).collect();
    let mut want: Vec<String> = ["S1", "S2", "S3"]
        .iter()
        .map(|id| format!("core:{id}"))
        .collect();
    want.extend((1..=11).map(|n| format!("core:R{n}")));
    want.extend((15..=19).map(|n| format!("core:R{n}")));
    want.extend((1..=16).map(|n| format!("english:E{n}")));
    assert_eq!(listed, want);
    let reserved: Vec<String> = registry.reserved().iter().map(RuleId::to_string).collect();
    assert_eq!(reserved, ["core:R12", "core:R13", "core:R14"]);
    assert_eq!(registry.reserved_chapters(), [EFFECTS]);
}

#[test]
fn the_registry_is_the_spec_headings() {
    let chapters = chapters();
    let read: Vec<(&str, &str)> = chapters
        .iter()
        .map(|(name, text)| (*name, text.as_str()))
        .collect();
    assert_eq!(
        read_registry(&read).rules(),
        Registry::shipped().rules(),
        "the registry in pappaya-diag and the spec's rule headings differ"
    );
}

#[test]
fn the_reserved_rules_are_the_ones_the_core_chapter_reserves() {
    let core = read(CORE_CHAPTER);
    let sentence = core
        .lines()
        .find(|line| line.contains("are reserved for the effects chapter"))
        .expect("the core chapter reserves rules for the effects chapter");
    let named: Vec<String> = Regex::new(r"\b[A-Z][0-9]{1,2}\b")
        .expect("a pattern")
        .find_iter(sentence)
        .map(|found| format!("core:{}", found.as_str()))
        .collect();
    let reserved: Vec<String> = Registry::shipped()
        .reserved()
        .iter()
        .map(RuleId::to_string)
        .collect();
    assert_eq!(named, reserved);
}

const RESERVING_LIST: &str = "Rules R12, R13 and R14 (audio, playout and barge-in, once effects) are reserved for the effects chapter.";

fn core_reserving(written: &str) -> Registry {
    let core = read(CORE_CHAPTER);
    assert!(
        core.contains(RESERVING_LIST),
        "the core chapter's reserving sentence"
    );
    let changed = core.replacen(RESERVING_LIST, written, 1);
    read_registry(&[(CORE, &changed)]).with_reservations()
}

fn why_in_core(registry: &Registry, id: &str) -> Result<RuleId, Why> {
    registry
        .resolve(&Reference {
            source: "the changed core chapter",
            within: Some(CORE),
            text: id,
        })
        .map_err(|unresolved| unresolved.why)
}

#[test]
fn the_reserved_rules_follow_the_reserving_sentence_when_it_changes() {
    let registry = core_reserving(
        "Rules R12 and R13 (audio and playout) are reserved for the effects chapter.",
    );
    assert_eq!(names(&registry.reserved()), ["core:R12", "core:R13"]);
    assert_eq!(why_in_core(&registry, "R13"), Err(Why::Reserved));
    assert_eq!(why_in_core(&registry, "R14"), Err(Why::Unknown));
    let unreserved = read_registry(&[(CORE, &read(CORE_CHAPTER))]);
    assert_eq!(names(&unreserved.reserved()), Vec::<String>::new());
}

#[test]
fn a_reserving_sentence_wrapped_over_lines_reserves_its_whole_list() {
    let registry = core_reserving(
        "Rules R12, R13 and\nR14 (audio, playout and barge-in, once effects)\nare reserved for the\neffects chapter.",
    );
    assert_eq!(
        names(&registry.reserved()),
        ["core:R12", "core:R13", "core:R14"]
    );
    for id in ["R12", "R13", "R14"] {
        assert_eq!(why_in_core(&registry, id), Err(Why::Reserved), "{id}");
    }
}

#[test]
fn a_rule_named_in_the_reserving_sentences_explanation_is_not_reserved() {
    let registry = core_reserving(
        "Rules R12, R13 and R14 (audio, playout and barge-in, once effects, see R4) are reserved for the effects chapter, unlike R5.",
    );
    assert_eq!(
        names(&registry.reserved()),
        ["core:R12", "core:R13", "core:R14"]
    );
    for id in ["R4", "R5"] {
        let rule = why_in_core(&registry, id).expect("a rule of the core chapter");
        assert_eq!((rule.chapter(), rule.id()), (CORE, id));
    }
}

#[test]
fn a_sentence_ending_inside_the_reserving_sentences_brackets_keeps_the_declared_list() {
    for written in [
        "Rules R12, R13 and R14 (audio, playout and barge-in. See R4.) are reserved for the effects chapter.",
        "Rules R12, R13 and R14 (e.g. R4, audio, playout and barge-in) are reserved for the effects chapter.",
        "Rules R12, R13 and R14 (audio (see R4. Then R5.) and playout) are reserved for the effects chapter.",
    ] {
        let registry = core_reserving(written);
        assert_eq!(
            names(&registry.reserved()),
            ["core:R12", "core:R13", "core:R14"],
            "{written}"
        );
        for id in ["R12", "R13", "R14"] {
            assert_eq!(
                why_in_core(&registry, id),
                Err(Why::Reserved),
                "{written}: {id}"
            );
        }
        for id in ["R4", "R5"] {
            let rule = why_in_core(&registry, id).expect("a rule of the core chapter");
            assert_eq!((rule.chapter(), rule.id()), (CORE, id), "{written}");
        }
    }
}

#[test]
fn every_rule_heading_resolves_to_itself() {
    let chapters = chapters();
    let registry = Registry::shipped();
    for cited in headings(&chapters) {
        let rule = resolves_to_one_heading(&registry, &chapters, &cited).unwrap();
        assert_eq!(
            (rule.chapter(), rule.id()),
            (cited.within.unwrap(), cited.text.as_str())
        );
    }
}

#[test]
fn every_producer_rule_resolves_to_one_heading() {
    all_resolve(&producer_rules());
}

#[test]
fn every_code_table_rule_resolves_to_one_heading() {
    all_resolve(&table_rules(&chapters()));
}

#[test]
fn every_conformance_case_rule_resolves_to_one_heading() {
    let (cited, problems) = conformance_rules();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(cited.len() >= 800, "only {} cases cite a rule", cited.len());
    all_resolve(&cited);
}

#[test]
fn a_malformed_rule_in_a_text_form_is_caught_and_refused() {
    let written = "`G0006 (E0100)`, `E0105 (r7)`, `E0105 ()` and `P0001 (core:S2)`";
    let found = text_form_rules("fixture text form", ENGLISH, written);
    let rules: Vec<&str> = found.iter().map(|(_, cited)| cited.text.as_str()).collect();
    assert_eq!(rules, ["E0100", "r7", "", "core:S2"]);
    let registry = Registry::shipped();
    let reasons: Vec<Result<String, Why>> = found
        .iter()
        .map(|(_, cited)| {
            registry
                .resolve(&Reference {
                    source: &cited.source,
                    within: cited.within,
                    text: &cited.text,
                })
                .map(|rule| rule.to_string())
                .map_err(|refused| refused.why)
        })
        .collect();
    assert_eq!(
        reasons,
        [
            Err(Why::Code),
            Err(Why::NotAnId),
            Err(Why::NotAnId),
            Ok("core:S2".to_string())
        ]
    );
}

#[test]
fn a_rule_heading_is_complete_bold_markup_around_a_rule_id() {
    for (line, want) in [
        ("**R4 Immutability.** A local", Some("R4")),
        ("**R4\tImmutability.** A local", Some("R4")),
        ("**E16** This program", Some("E16")),
        ("**E99*", None),
        ("**E99* text", None),
        ("**R4 Immutability. A local", None),
        ("**Codes:** `P` is a syntax error", None),
        ("- **R4 Immutability.**", None),
        ("**R100 Big.**", None),
    ] {
        assert_eq!(rule_heading(line), want, "{line:?}");
    }
}

#[test]
fn a_chapter_with_two_headings_for_one_rule_is_refused() {
    let twice = "# Alpha\n\n**E1 One.** First.\n\n**E1\tUno.** Again.\n";
    let duplicate = Registry::read(&[("alpha", twice)]).expect_err("two E1 headings");
    assert_eq!(
        (duplicate.chapter.as_str(), duplicate.id.as_str()),
        ("alpha", "E1")
    );
    let message = duplicate.to_string();
    assert!(
        message.contains("alpha") && message.contains("`E1`"),
        "{message}"
    );
    let beside = Registry::read(&[("alpha", "**E1 One.**\n"), ("beta", "**E1 Uno.**\n")]);
    assert!(
        beside.is_ok(),
        "one heading in each of two chapters is no duplicate"
    );
}

#[test]
fn the_conformance_runner_reads_a_tab_after_a_rule_id() {
    let (_scratch, spec) =
        core_with(|text| text.replace("**R4 Immutability.**", "**R4\tImmutability.**"));
    let report = run_suite(&repo_root().join("conformance"), &spec);
    assert!(
        report.unknown_rules.is_empty(),
        "{:?}",
        report.unknown_rules
    );
    assert!(
        report.untested_rules.is_empty(),
        "{:?}",
        report.untested_rules
    );
    assert!(report.failed.is_empty(), "{:?}", report.failed);
}

#[test]
fn the_conformance_runner_ignores_incomplete_bold_markup() {
    let (_scratch, spec) = core_with(|text| format!("{text}\n**R99*\n"));
    let report = run_suite(&repo_root().join("conformance"), &spec);
    assert!(
        report.untested_rules.is_empty(),
        "{:?}",
        report.untested_rules
    );
    assert!(
        report.unknown_rules.is_empty(),
        "{:?}",
        report.unknown_rules
    );
}

#[test]
fn the_conformance_runner_reports_a_reserved_rule_as_unknown() {
    let scratch = Scratch::new();
    scratch.file("reserved.papx", "function main() {\n}\n");
    scratch.file("reserved.expect", "rule: R12\nexpect: exit 0\n");
    let report = run_suite(scratch.dir(), &repo_root().join(CORE_CHAPTER));
    let unknown: Vec<(String, String)> = report
        .unknown_rules
        .iter()
        .map(|(file, rule)| {
            (
                file.file_name().unwrap().to_string_lossy().into_owned(),
                rule.clone(),
            )
        })
        .collect();
    assert_eq!(unknown, [("reserved.papx".to_string(), "R12".to_string())]);
}

#[test]
fn every_written_code_and_rule_pair_resolves_and_matches_its_table() {
    let chapters = chapters();
    let tables: Vec<(String, String, String)> = chapters
        .iter()
        .flat_map(|(_, text)| code_table(text))
        .collect();
    let pairs = text_form_rules(ENGLISH_CHAPTER, ENGLISH, chapter_text(&chapters, ENGLISH));
    assert!(
        pairs
            .iter()
            .any(|(code, cited)| code == "G0006" && cited.text == "E4"),
        "E15.1's text form `G0006 (E4)` is missing"
    );
    assert!(
        pairs
            .iter()
            .any(|(code, cited)| code == "E0105" && cited.text == "R7"),
        "E15.2's text form `E0105 (R7)` is missing"
    );
    for (code, cited) in &pairs {
        let row = tables
            .iter()
            .find(|(id, _, _)| id == code)
            .unwrap_or_else(|| panic!("{}: {code} is in no code table", cited.source));
        assert_eq!(
            row.1, cited.text,
            "{}: `{code} ({})` names another rule than its code table",
            cited.source, cited.text
        );
    }
    let cited: Vec<Cited> = pairs.into_iter().map(|(_, cited)| cited).collect();
    all_resolve(&cited);
}

#[test]
fn every_rule_check_reports_resolves_to_one_heading() {
    let mut cited = Vec::new();
    for (file, program) in [
        ("program.papx", STRICT_PROGRAM),
        ("program.papx", STRICT_UNPARSED),
    ] {
        let json = text(&checked(file, program, true).stdout);
        cited.extend(json_rules(
            "strict check --json",
            CORE,
            &json,
            "diagnostics",
        ));
        let shown = text(&checked(file, program, false).stderr);
        cited.extend(
            text_form_rules("strict check", CORE, &shown)
                .into_iter()
                .map(|(_, one)| one),
        );
    }
    for program in [ENGLISH_TWICE, ENGLISH_UNCOVERED] {
        let json = text(&checked("main.pap", program, true).stdout);
        cited.extend(json_rules(
            "English check --json",
            ENGLISH,
            &json,
            "refusals",
        ));
        let shown = text(&checked("main.pap", program, false).stderr);
        cited.extend(
            text_form_rules("English check", ENGLISH, &shown)
                .into_iter()
                .map(|(_, one)| one),
        );
    }
    assert_eq!(cited.len(), 9);
    all_resolve(&cited);
}

#[test]
fn an_unknown_rule_is_refused() {
    let refused = refusal(&Registry::shipped(), "fixture one", None, "core:R99");
    assert_eq!(
        (&refused.why, refused.source.as_str(), refused.text.as_str()),
        (&Why::Unknown, "fixture one", "core:R99")
    );
    let message = refused.to_string();
    says_source_and_id(&message, "fixture one", "core:R99");
    assert!(message.contains("names no rule"), "{message}");
}

#[test]
fn a_reserved_rule_is_refused() {
    let registry = Registry::shipped();
    for (within, text, why) in [
        (None, "core:R12", Why::Reserved),
        (Some(CORE), "R13", Why::Reserved),
        (None, "R14", Why::Reserved),
        (None, "effects:R1", Why::ReservedChapter),
    ] {
        let refused = refusal(&registry, "fixture two", within, text);
        assert_eq!(
            (&refused.why, refused.source.as_str(), refused.text.as_str()),
            (&why, "fixture two", text)
        );
        let message = refused.to_string();
        says_source_and_id(&message, "fixture two", text);
        assert!(message.contains("reserved"), "{message}");
    }
}

#[test]
fn a_code_in_a_rule_column_is_refused() {
    let registry = Registry::shipped();
    for (within, text) in [
        (None, "E0100"),
        (Some(CORE), "E0100"),
        (Some(ENGLISH), "E0100"),
        (None, "core:E0100"),
    ] {
        let refused = refusal(&registry, "fixture three", within, text);
        assert_eq!(
            (&refused.why, refused.source.as_str(), refused.text.as_str()),
            (&Why::Code, "fixture three", text)
        );
        let message = refused.to_string();
        says_source_and_id(&message, "fixture three", text);
        assert!(message.contains("a code, not a rule"), "{message}");
    }
}

#[test]
fn a_bare_id_two_chapters_define_is_refused_outside_both() {
    let alpha = "# Alpha\n\n**E1 One.** The first rule of alpha.\n";
    let beta = "# Beta\n\n**E1 Uno.** The first rule of beta.\n\n**E2 Dos.** Another.\n";
    let registry = read_registry(&[("alpha", alpha), ("beta", beta)]);
    let refused = refusal(&registry, "fixture four", None, "E1");
    match &refused.why {
        Why::Ambiguous(rules) => assert_eq!(names(rules), ["alpha:E1", "beta:E1"]),
        other => panic!("bare E1 must be ambiguous, not {other:?}"),
    }
    assert_eq!(
        (refused.source.as_str(), refused.text.as_str()),
        ("fixture four", "E1")
    );
    let message = refused.to_string();
    says_source_and_id(&message, "fixture four", "E1");
    assert!(
        message.contains("alpha:E1") && message.contains("beta:E1"),
        "the refusal must name both rules: {message}"
    );
    for (within, want) in [("alpha", "alpha:E1"), ("beta", "beta:E1")] {
        let inside = registry
            .resolve(&Reference {
                source: "fixture ambiguous",
                within: Some(within),
                text: "E1",
            })
            .expect("a bare id resolves inside its own chapter");
        assert_eq!(inside.to_string(), want);
    }
    let unique = registry
        .resolve(&Reference {
            source: "fixture ambiguous",
            within: None,
            text: "E2",
        })
        .expect("an id one chapter defines resolves anywhere");
    assert_eq!(unique.to_string(), "beta:E2");
}

#[test]
fn a_rule_and_a_code_never_resolve_to_each_other() {
    let registry = Registry::shipped();
    let rule = registry
        .resolve(&Reference {
            source: "fixture shapes",
            within: Some(CORE),
            text: "R1",
        })
        .expect("R1 is a rule");
    assert_eq!(rule.to_string(), "core:R1");
    for text in ["R0001", "E0004", "G0006"] {
        let refused = refusal(&registry, "fixture shapes", Some(ENGLISH), text);
        assert_eq!(refused.why, Why::Code, "{text}");
    }
    for (text, why) in [
        ("E", Why::NotAnId),
        ("E100", Why::NotAnId),
        ("E04", Why::NotAnId),
        ("core:", Why::NotAnId),
        (":E4", Why::UnknownChapter),
        ("e4", Why::NotAnId),
        ("core:E4:x", Why::NotAnId),
    ] {
        let refused = refusal(&registry, "fixture shapes", Some(ENGLISH), text);
        assert_eq!(refused.why, why, "{text}");
        says_source_and_id(&refused.to_string(), "fixture shapes", text);
    }
}

#[test]
fn canonical_ids_resolve_across_chapters() {
    let registry = Registry::shipped();
    for (within, text, want) in [
        (None, "core:R11", "core:R11"),
        (Some(ENGLISH), "core:S3", "core:S3"),
        (Some(CORE), "english:E15", "english:E15"),
        (Some(ENGLISH), "R7", "core:R7"),
        (Some(CORE), "E4", "english:E4"),
    ] {
        let rule = registry
            .resolve(&Reference {
                source: "fixture canonical",
                within,
                text,
            })
            .unwrap_or_else(|refused| panic!("{refused}"));
        assert_eq!(rule.to_string(), want);
    }
    let refused = refusal(&registry, "fixture canonical", None, "english:R7");
    assert_eq!(refused.why, Why::Unknown);
    says_source_and_id(&refused.to_string(), "fixture canonical", "english:R7");
    let refused = refusal(&registry, "fixture canonical", None, "voice:E4");
    assert_eq!(refused.why, Why::UnknownChapter);
    says_source_and_id(&refused.to_string(), "fixture canonical", "voice:E4");
}

#[test]
fn legacy_strict_check_json_is_unchanged_byte_for_byte() {
    let out = checked("program.papx", STRICT_PROGRAM, true);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(text(&out.stdout), STRICT_JSON);
    let out = checked("program.papx", STRICT_UNPARSED, true);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(text(&out.stdout), STRICT_UNPARSED_JSON);
}

#[test]
fn legacy_strict_text_is_unchanged_byte_for_byte() {
    let out = checked("program.papx", STRICT_PROGRAM, false);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(text(&out.stderr), STRICT_TEXT);
}

#[test]
fn legacy_english_check_json_is_unchanged_byte_for_byte() {
    for (program, want) in [
        (ENGLISH_TWICE, ENGLISH_TWICE_JSON),
        (ENGLISH_UNCOVERED, ENGLISH_UNCOVERED_JSON),
        (ENGLISH_NEAR_NAME, ENGLISH_NEAR_NAME_JSON),
        (ENGLISH_RESERVED, ENGLISH_RESERVED_JSON),
        (ENGLISH_KELVIN, ENGLISH_KELVIN_JSON),
        (ENGLISH_CURLY, ENGLISH_CURLY_JSON),
        (ENGLISH_UNDERSCORE, ENGLISH_UNDERSCORE_JSON),
    ] {
        let out = checked("main.pap", program, true);
        assert_eq!(out.status.code(), Some(3));
        assert_eq!(text(&out.stdout), want);
    }
}

#[test]
fn the_text_refusal_form_keeps_a_g_code_and_shows_a_core_code_as_e15() {
    for (program, want) in [
        (ENGLISH_TWICE, ENGLISH_TWICE_TEXT),
        (ENGLISH_UNCOVERED, ENGLISH_UNCOVERED_TEXT),
    ] {
        let out = checked("main.pap", program, false);
        assert_eq!(out.status.code(), Some(3));
        assert_eq!(text(&out.stderr), want);
    }
}

#[test]
fn every_code_in_both_code_tables_is_unchanged() {
    let chapters = chapters();
    for (chapter, want) in [
        (CORE, CORE_CODE_TABLE.as_slice()),
        (ENGLISH, ENGLISH_CODE_TABLE.as_slice()),
    ] {
        let found = code_table(chapter_text(&chapters, chapter));
        let want: Vec<(String, String, String)> = want
            .iter()
            .map(|(code, rule, meaning)| (code.to_string(), rule.to_string(), meaning.to_string()))
            .collect();
        assert_eq!(found, want, "the {chapter} code table changed");
    }
    let in_code: Vec<(&str, &str)> = Code::ALL
        .iter()
        .map(|code| (code.id(), code.rule()))
        .chain(GCode::ALL.iter().map(|code| (code.id(), code.rule())))
        .collect();
    let in_tables: Vec<(&str, &str)> = CORE_CODE_TABLE
        .iter()
        .chain(ENGLISH_CODE_TABLE.iter())
        .map(|(code, rule, _)| (*code, *rule))
        .collect();
    assert_eq!(in_code, in_tables);
}

#[test]
fn r16_says_a_rule_is_a_registry_id() {
    let core = read(CORE_CHAPTER);
    let start = core.find("**R16 Diagnostics.**").expect("R16");
    let end = core[start..].find("**R17").expect("R17 after R16") + start;
    let r16 = &core[start..end];
    for words in [
        "registry id",
        "shown bare in text",
        "canonical in the versioned diagnostic format",
        "`core:R4`",
    ] {
        assert!(r16.contains(words), "R16 must say {words:?}:\n{r16}");
    }
}
