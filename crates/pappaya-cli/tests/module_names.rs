mod root;

use std::cell::RefCell;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::rc::Rc;
use std::sync::LazyLock;

use pappaya_check::{BuiltinReturns, BuiltinSlot, LaterBuiltin, with_later_builtins};
use pappaya_cli::english::run_english;
use pappaya_diag::Code;
use pappaya_diag::rules::rule_heading;
use pappaya_english::{GCode, Kind, SourceFile, say_back};
use pappaya_interp::SystemHost;
use pappaya_syntax::ast::Mode;
use pappaya_syntax::{parse, render};
use regex::Regex;
use root::repo_root;

const CORE_CHAPTER: &str = "spec/pappaya-v0.md";
const ENGLISH_CHAPTER: &str = "spec/english-v0.md";
const ENGLISH_CASES: &str = "spec/english-conformance";
const R11_HEADING: &str = "**R11 ";
const RULE_MARKER: &str = "- **Reserved for modules: names across modules.** ";
const CASES_MARKER: &str = "- Five cases show this rule; each becomes a case of `spec/english-conformance/` when modules land. ";
const RESERVED_CODE: &str = "E0114";
const THIS_TEST: &str = "crates/pappaya-cli/tests/module_names.rs";

const STATED: [&str; 16] = [
    "Pappaya has no modules yet",
    "so that adding them changes no accepted program",
    "a file uses one with a use sentence such as",
    "two modules may each define `format`, and E4.3's one name space for options, constants, adjectives and procedures is each module's own",
    "Another module's item is named by that module's name, `::` and the item's name, wherever the item's own name may stand",
    "so a qualified name is never read as a field or option access",
    "This is a naming model, not strict syntax: the strict parser refuses `::` (`P0001`, S2) now and after modules land",
    "the reader maps a program and the modules it uses to one flat strict program, in which each module item has one strict name made from its module's path and its own name",
    "An unqualified item name means the module's own item, else the item of the one imported module that defines it, else a built-in",
    "so a built-in added later never changes a name that the module or a module it imports defines",
    "Which item an unqualified name means is decided when the name is looked up, before arguments are counted or kinds checked",
    "a name that two imported modules define and the module itself does not is `E0114` at its unqualified use, even when only one of them could take its arguments, so E11.1 never drops a reading first",
    "In English the use is a sentence, and the refusal is reported there, when the sentence's names are read (E15.3), as E15.2 reports a core diagnostic",
    "The say-back says a qualified name quoted with its module",
    "the quoted name reads back to the same item of the flat program",
    "Today a qualified name is `P0001` (S2), and a use sentence, or a sentence that holds a quoted qualified name, is refused with a `G` code",
];

const QUALIFIED: [&str; 3] = ["text::format(1)", "text::Size.Small", "text::Page {}"];
const QUOTED: [&str; 2] = ["'text::format'", "'text::Size.Small'"];

const USE_TEXT: &str = r#"Use the module "text"."#;
const USE_MONEY: &str = r#"Use the module "money"."#;
const USE_NUMBERS: &str = r#"Use the module "numbers"."#;
const FORMAT_HEAD: &str = "To format using n (number), giving text:";
const WIDE_FORMAT_HEAD: &str = "To format using n (number) and places (number), giving text:";
const TEXT_STEP: &str = r##"1. Give back "#" followed by the n as text."##;
const MONEY_STEP: &str = r#"1. Give back "$" followed by the n as text."#;
const SAY_TEXT_FORMAT: &str = "Say the result of 'text::format' using 1.";
const SAY_MONEY_FORMAT: &str = "Say the result of 'money::format' using 2.";
const SAY_FORMAT: &str = "Say the result of format using 1.";
const TWICE_HEAD: &str = "To 'twice' using n (number), giving number:";
const TWICE_STEP: &str = "1. Give back the n plus 1.";
const BUMPED_HEAD: &str = "To bumped using n (number), giving number:";
const BUMPED_STEP: &str = "1. Give back the result of 'twice' using n.";
const SAY_NUMBERS_TWICE: &str = "Say the result of 'numbers::twice' using 3.";
const SAY_TWICE: &str = "Say the result of 'twice' using 3.";
const SAY_NUMBERS_BUMPED: &str = "Say the result of 'numbers::bumped' using 3.";

const ROUND_TRIP: &str = "that say-back is accepted, maps to the same flat strict program as the accepted case, tree for tree as E13.2 compares them, and says back to itself (E13.1)";
const LATER_OUTPUT: &str =
    "which prints `4` three times with the test-only built-in `twice` or without it";

const ACCEPTED_MAIN: [&str; 4] = [USE_TEXT, USE_MONEY, SAY_TEXT_FORMAT, SAY_MONEY_FORMAT];
const REFUSED_MAIN: [&str; 3] = [USE_TEXT, USE_MONEY, SAY_FORMAT];
const LATER_MAIN: [&str; 4] = [
    USE_NUMBERS,
    SAY_NUMBERS_TWICE,
    SAY_TWICE,
    SAY_NUMBERS_BUMPED,
];

const LATER_TWICE: LaterBuiltin = LaterBuiltin {
    name: "twice",
    params: &[(Mode::Read, BuiltinSlot::Int)],
    returns: BuiltinReturns::Int,
    definition: "function twice(n: Int) -> Int {\n    return n * 2;\n}\n",
};

struct Case {
    opening: &'static str,
    name: &'static str,
    shows: &'static [&'static str],
    says: &'static [&'static str],
}

impl Case {
    fn label(&self) -> String {
        format!("{}, `{}`: ", self.opening, self.name)
    }
}

const CASES: [Case; 5] = [
    Case {
        opening: "Accepted",
        name: "spec/english-conformance/e4-module-items-named-by-module",
        shows: &[
            FORMAT_HEAD,
            TEXT_STEP,
            MONEY_STEP,
            USE_TEXT,
            USE_MONEY,
            SAY_TEXT_FORMAT,
            SAY_MONEY_FORMAT,
        ],
        says: &[
            "the folder `money` holds a procedure of the same head",
            "which prints `#1` and then `$2`",
        ],
    },
    Case {
        opening: "Refused",
        name: "spec/english-conformance/e4-unqualified-name-from-two-modules",
        shows: &[USE_TEXT, USE_MONEY, SAY_FORMAT],
        says: &[
            "the same folders `text` and `money`",
            "which is `E0114` at that sentence",
        ],
    },
    Case {
        opening: "Refused at lookup",
        name: "spec/english-conformance/e4-unqualified-name-from-two-modules-of-different-arity",
        shows: &[WIDE_FORMAT_HEAD, USE_TEXT, USE_MONEY, SAY_FORMAT],
        says: &[
            "so only `text`'s procedure takes one number",
            "is still `E0114` at that sentence",
        ],
    },
    Case {
        opening: "Said back",
        name: "spec/english-conformance/e12-module-items-said-with-their-module",
        shows: &[
            USE_TEXT,
            USE_MONEY,
            SAY_TEXT_FORMAT,
            SAY_MONEY_FORMAT,
            FORMAT_HEAD,
        ],
        says: &[
            "in `main.pap`, then `text`'s procedure and then `money`'s",
            ROUND_TRIP,
        ],
    },
    Case {
        opening: "A later built-in",
        name: "spec/english-conformance/e4-module-item-named-like-a-later-built-in",
        shows: &[
            TWICE_HEAD,
            TWICE_STEP,
            BUMPED_HEAD,
            BUMPED_STEP,
            USE_NUMBERS,
            SAY_NUMBERS_TWICE,
            SAY_TWICE,
            SAY_NUMBERS_BUMPED,
        ],
        says: &[
            LATER_OUTPUT,
            "inside `numbers` its own `twice` wins, and in `main.pap` the one imported module's does",
        ],
    },
];

#[derive(Debug, PartialEq, Eq)]
enum CodeProblem {
    NotACheckerSpelling,
    NotNamedByTheRule,
    MeansACheckerCode,
    MeansAReaderCode,
    RowOfTheCodeTable(&'static str),
    NamedOutsideTheRule(&'static str),
}

#[derive(Debug, PartialEq, Eq)]
enum CaseProblem {
    OutOfOrder,
    Missing(&'static str),
    NotShown(&'static str, &'static str),
    NotSaid(&'static str, &'static str),
    NotAnEnglishCase(&'static str),
    AlreadyACase(&'static str),
}

fn read(relative: &str) -> String {
    fs::read_to_string(repo_root().join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn ends_a_rule(line: &str) -> bool {
    rule_heading(line).is_some() || line.starts_with("## ")
}

fn bullets(text: &str) -> Result<(&str, &str), String> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.starts_with(R11_HEADING))
        .ok_or("the chapter has no R11")?;
    let end = lines[start + 1..]
        .iter()
        .position(|line| ends_a_rule(line))
        .map_or(lines.len(), |after| start + 1 + after);
    let marked: Vec<usize> = (0..lines.len())
        .filter(|&at| lines[at].starts_with(RULE_MARKER))
        .collect();
    let [rule] = marked.as_slice() else {
        return Err(format!(
            "the rule reserved for modules appears {} times, not once",
            marked.len()
        ));
    };
    if !(start < *rule && *rule < end) {
        return Err("the rule reserved for modules must sit in R11".to_string());
    }
    let cases = rule + 1;
    if cases >= end || !lines[cases].starts_with(CASES_MARKER) {
        return Err("the rule's cases must follow it straight away, inside R11".to_string());
    }
    let listed = lines
        .iter()
        .filter(|line| line.starts_with(CASES_MARKER))
        .count();
    if listed != 1 {
        return Err(format!("the cases appear {listed} times, not once"));
    }
    Ok((lines[*rule], lines[cases]))
}

fn is_code(cell: &str) -> bool {
    let mut chars = cell.chars();
    chars.next().is_some_and(|first| first.is_ascii_uppercase())
        && chars.as_str().len() == 4
        && chars.all(|c| c.is_ascii_digit())
}

fn code_rows(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            match cells.as_slice() {
                ["", code, _, _, ""] if is_code(code) => Some(code.to_string()),
                _ => None,
            }
        })
        .collect()
}

fn code_problems(core: &str, english: &str, code: &str, own: [&str; 2]) -> Vec<CodeProblem> {
    let mut found = Vec::new();
    if !code.starts_with('E') {
        found.push(CodeProblem::NotACheckerSpelling);
    }
    if !own[0].contains(&format!("`{code}`")) {
        found.push(CodeProblem::NotNamedByTheRule);
    }
    if Code::from_id(code).is_some() {
        found.push(CodeProblem::MeansACheckerCode);
    }
    if GCode::ALL
        .iter()
        .any(|english_code| english_code.id() == code)
    {
        found.push(CodeProblem::MeansAReaderCode);
    }
    for (chapter, text) in [(CORE_CHAPTER, core), (ENGLISH_CHAPTER, english)] {
        if code_rows(text).iter().any(|row| row == code) {
            found.push(CodeProblem::RowOfTheCodeTable(chapter));
        }
        if text
            .lines()
            .any(|line| line.contains(code) && !own.contains(&line))
        {
            found.push(CodeProblem::NamedOutsideTheRule(chapter));
        }
    }
    found
}

fn case_starts(text: &str, cases: &[Case]) -> Vec<Option<usize>> {
    cases.iter().map(|case| text.find(&case.label())).collect()
}

fn segment<'t>(text: &'t str, starts: &[Option<usize>], start: usize) -> &'t str {
    let end = starts
        .iter()
        .flatten()
        .copied()
        .filter(|&other| other > start)
        .min()
        .unwrap_or(text.len());
    &text[start..end]
}

fn case_problems(text: &str, cases: &[Case]) -> Vec<CaseProblem> {
    let mut found = Vec::new();
    let starts = case_starts(text, cases);
    let placed: Vec<usize> = starts.iter().flatten().copied().collect();
    if !placed.is_sorted() {
        found.push(CaseProblem::OutOfOrder);
    }
    for (case, start) in cases.iter().zip(&starts) {
        let Some(start) = *start else {
            found.push(CaseProblem::Missing(case.name));
            continue;
        };
        let own = segment(text, &starts, start);
        for &shown in case.shows {
            if !own.contains(&format!("`{shown}`")) {
                found.push(CaseProblem::NotShown(case.name, shown));
            }
        }
        for &said in case.says {
            if !own.contains(said) {
                found.push(CaseProblem::NotSaid(case.name, said));
            }
        }
        found.extend(future_case_problem(case.name));
    }
    found
}

fn future_case_problem(name: &'static str) -> Option<CaseProblem> {
    let Some((ENGLISH_CASES, case)) = name.rsplit_once('/') else {
        return Some(CaseProblem::NotAnEnglishCase(name));
    };
    let taken = fs::read_dir(repo_root().join(ENGLISH_CASES))
        .expect("the English cases folder")
        .filter_map(Result::ok)
        .any(|entry| Path::new(&entry.file_name()).file_stem() == Some(OsStr::new(case)));
    taken.then_some(CaseProblem::AlreadyACase(name))
}

fn problems(text: &str) -> Vec<String> {
    let (rule, cases) = match bullets(text) {
        Ok(found) => found,
        Err(problem) => return vec![problem],
    };
    let mut found = Vec::new();
    for phrase in STATED {
        if !rule.contains(phrase) {
            found.push(format!("the rule must say {phrase:?}"));
        }
    }
    for form in QUALIFIED.iter().chain(&QUOTED).chain([&USE_TEXT]) {
        if !rule.contains(&format!("`{form}`")) {
            found.push(format!("the rule must show `{form}`"));
        }
    }
    let english = read(ENGLISH_CHAPTER);
    found.extend(
        code_problems(text, &english, RESERVED_CODE, [rule, cases])
            .iter()
            .map(|problem| format!("{problem:?}")),
    );
    found.extend(
        case_problems(cases, &CASES)
            .iter()
            .map(|problem| format!("{problem:?}")),
    );
    if !cases.contains(&format!("`{THIS_TEST}`")) || !repo_root().join(THIS_TEST).is_file() {
        found.push(format!("the cases must name their test, `{THIS_TEST}`"));
    }
    found
}

#[test]
fn r11_reserves_the_naming_rule_for_modules_with_its_five_cases() {
    let found = problems(&read(CORE_CHAPTER));
    assert!(found.is_empty(), "{}", found.join("\n"));
}

fn within(text: &str, region: &str, change: impl Fn(&str) -> String) -> String {
    text.replacen(region, &change(region), 1)
}

fn without(text: &str, line: &str) -> String {
    text.replacen(&format!("{line}\n"), "", 1)
}

#[test]
fn the_spec_test_fails_when_the_rule_or_a_case_goes_or_drifts() {
    let text = read(CORE_CHAPTER);
    let (rule, cases) = bullets(&text).expect("the rule and its cases");
    let both = format!("{rule}\n{cases}\n");
    let moved_before_r11 =
        text.replacen(&both, "", 1)
            .replacen(R11_HEADING, &format!("{both}{R11_HEADING}"), 1);
    let code_row = "| E0113 | R11 | duplicate definition |";
    let mut mutants = vec![
        ("the rule deleted", without(&text, rule)),
        ("the cases deleted", without(&text, cases)),
        ("the rule and its cases moved before R11", moved_before_r11),
        (
            "the rule given twice",
            text.replacen(&both, &format!("{rule}\n{both}"), 1),
        ),
        (
            "the cases given twice",
            text.replacen(&both, &format!("{both}{cases}\n"), 1),
        ),
        ("R11 gone", text.replacen(R11_HEADING, "**R99 ", 1)),
        (
            "the cases split from the rule",
            text.replacen(&both, &format!("{rule}\n\n{cases}\n"), 1),
        ),
        (
            "the mark that reserves it for modules dropped",
            within(&text, rule, |line| {
                line.replace("Reserved for modules: names", "Names")
            }),
        ),
        (
            "the use sentence dropped from the rule",
            within(&text, rule, |line| {
                line.replace(&format!("`{USE_TEXT}`"), "a sentence")
            }),
        ),
        (
            "the qualified form written as a field",
            within(&text, rule, |line| line.replace("text::", "text.")),
        ),
        (
            "a qualified name read as a field",
            within(&text, rule, |line| {
                line.replace("never read as a field", "sometimes read as a field")
            }),
        ),
        (
            "the strict parser accepting the qualified form once modules land",
            within(&text, rule, |line| {
                line.replace("now and after modules land", "until modules land")
            }),
        ),
        (
            "modules kept apart in strict code",
            within(&text, rule, |line| {
                line.replace("one flat strict program", "one strict program per module")
            }),
        ),
        (
            "the built-ins put before the module's own items",
            within(&text, rule, |line| {
                line.replace(
                    "means the module's own item, else the item of the one imported module that defines it, else a built-in",
                    "means a built-in, else the module's own item",
                )
            }),
        ),
        (
            "the lookup put after the arguments are counted",
            within(&text, rule, |line| {
                line.replace(
                    "before arguments are counted or kinds checked",
                    "after arguments are counted and kinds checked",
                )
            }),
        ),
        (
            "a reading dropped for its arguments first",
            within(&text, rule, |line| {
                line.replace(
                    "so E11.1 never drops a reading first",
                    "so E11.1 drops the reading that cannot take them",
                )
            }),
        ),
        (
            "the refusal given a taken code",
            within(&text, &both, |lines| lines.replace("`E0114`", "`E0113`")),
        ),
        (
            "the kept code named outside the rule",
            within(&text, "**R3 Names and inference.**", |heading| {
                format!("{heading} `E0114` waits for modules.")
            }),
        ),
        (
            "the kept code added to the code table",
            text.replacen(
                code_row,
                &format!("{code_row}\n| E0114 | R11 | name defined by two imported modules |"),
                1,
            ),
        ),
        (
            "the English report dropped",
            within(&text, rule, |line| {
                line.replace(
                    "In English the use is a sentence, and the refusal is reported there",
                    "In English it is refused",
                )
            }),
        ),
        (
            "the say-back said in words",
            within(&text, rule, |line| {
                line.replace("'text::format'", "format from text")
            }),
        ),
        (
            "the claim that today refuses every form dropped",
            within(&text, rule, |line| {
                line.replace("Today a qualified name is `P0001` (S2)", "A qualified name")
            }),
        ),
        (
            "the import setup removed",
            within(&text, cases, |line| {
                line.replace(&format!("`{USE_TEXT}`, "), "")
                    .replace(&format!("`{USE_MONEY}`, "), "")
            }),
        ),
        (
            "the round trip reversed",
            within(&text, cases, |line| {
                line.replace(
                    "maps to the same flat strict program",
                    "maps to a different flat strict program",
                )
            }),
        ),
        (
            "the later built-in winning",
            within(&text, cases, |line| {
                line.replace("prints `4` three times", "prints `4`, `6` and `4`")
            }),
        ),
        (
            "the cases swapped",
            within(&text, cases, |line| {
                line.replace("Refused, `", "Kept, `")
                    .replace("Accepted, `", "Refused, `")
                    .replace("Kept, `", "Accepted, `")
            }),
        ),
        (
            "the cases moved to the strict suite",
            within(&text, cases, |line| {
                line.replace("spec/english-conformance/e", "conformance/r11-top-level/e")
            }),
        ),
        (
            "the test unnamed",
            within(&text, cases, |line| line.replace(THIS_TEST, "a test")),
        ),
    ];
    let starts = case_starts(cases, &CASES);
    for (case, start) in CASES.iter().zip(&starts) {
        let own = segment(cases, &starts, start.expect("every case is listed"));
        mutants.push((
            case.opening,
            within(&text, own, |region| {
                region.replace(&format!("`{}`", case.name), "a case")
            }),
        ));
        let shown = case.shows.iter().map(|shown| format!("`{shown}`"));
        let said = case.says.iter().map(|said| said.to_string());
        for phrase in shown.chain(said) {
            mutants.push((
                case.opening,
                within(&text, own, |region| region.replacen(&phrase, "", 1)),
            ));
        }
    }
    for (name, mutant) in mutants {
        assert_ne!(mutant, text, "the mutation {name} changed nothing");
        assert!(
            !problems(&mutant).is_empty(),
            "the spec test misses the mutation: {name}"
        );
    }
}

#[test]
fn a_code_with_a_meaning_is_not_free_to_keep() {
    let text = read(CORE_CHAPTER);
    let english = read(ENGLISH_CHAPTER);
    let (rule, cases) = bullets(&text).expect("the rule and its cases");
    assert_eq!(
        code_problems(&text, &english, RESERVED_CODE, [rule, cases]),
        []
    );
    assert_eq!(
        code_problems(&text, &english, "E0113", [rule, cases]),
        [
            CodeProblem::NotNamedByTheRule,
            CodeProblem::MeansACheckerCode,
            CodeProblem::RowOfTheCodeTable(CORE_CHAPTER),
            CodeProblem::NamedOutsideTheRule(CORE_CHAPTER),
            CodeProblem::NamedOutsideTheRule(ENGLISH_CHAPTER),
        ]
    );
    assert_eq!(
        code_problems(&text, &english, "G0006", [rule, cases]),
        [
            CodeProblem::NotACheckerSpelling,
            CodeProblem::NotNamedByTheRule,
            CodeProblem::MeansAReaderCode,
            CodeProblem::RowOfTheCodeTable(ENGLISH_CHAPTER),
            CodeProblem::NamedOutsideTheRule(ENGLISH_CHAPTER),
        ]
    );
}

#[test]
fn a_code_cell_with_a_wide_first_character_is_no_code() {
    assert!(is_code("E0114"));
    assert!(!is_code("É0114"));
    assert!(!is_code("E01145"));
    assert_eq!(
        code_rows("| É011 | R1 | wide |\n| E0114 | R11 | kept |"),
        ["E0114"]
    );
}

#[test]
fn the_cases_must_keep_their_order() {
    let reversed = [
        Case {
            opening: "Accepted",
            name: "spec/english-conformance/a-first-case",
            shows: &[],
            says: &[],
        },
        Case {
            opening: "Refused",
            name: "spec/english-conformance/a-second-case",
            shows: &[],
            says: &[],
        },
    ];
    assert_eq!(
        case_problems(
            "Refused, `spec/english-conformance/a-second-case`: x. Accepted, `spec/english-conformance/a-first-case`: y.",
            &reversed
        ),
        [CaseProblem::OutOfOrder]
    );
}

#[test]
fn a_case_must_show_its_code_and_say_its_outcome_in_its_own_part() {
    let one = [
        Case {
            opening: "Accepted",
            name: "spec/english-conformance/a-first-case",
            shows: &["Say 1."],
            says: &["which prints"],
        },
        Case {
            opening: "Refused",
            name: "spec/english-conformance/a-second-case",
            shows: &[],
            says: &[],
        },
    ];
    assert_eq!(
        case_problems(
            "Accepted, `spec/english-conformance/a-first-case`: x. Refused, `spec/english-conformance/a-second-case`: `Say 1.`, which prints 1.",
            &one
        ),
        [
            CaseProblem::NotShown("spec/english-conformance/a-first-case", "Say 1."),
            CaseProblem::NotSaid("spec/english-conformance/a-first-case", "which prints"),
        ]
    );
}

#[test]
fn a_future_case_must_be_new_and_an_english_case() {
    assert_eq!(
        future_case_problem("spec/english-conformance/e1-glossary-file"),
        Some(CaseProblem::AlreadyACase(
            "spec/english-conformance/e1-glossary-file"
        ))
    );
    assert_eq!(
        future_case_problem("spec/english-conformance/e12-arguments-name-taken"),
        Some(CaseProblem::AlreadyACase(
            "spec/english-conformance/e12-arguments-name-taken"
        ))
    );
    assert_eq!(
        future_case_problem("conformance/r11-top-level/module-items-named-by-module"),
        Some(CaseProblem::NotAnEnglishCase(
            "conformance/r11-top-level/module-items-named-by-module"
        ))
    );
    assert_eq!(
        future_case_problem("spec/english-conformance/e4-a-case-no-one-wrote"),
        None
    );
}

fn syntax_code(source: &str) -> Option<Code> {
    parse(source).err().map(|diagnostic| diagnostic.code)
}

static MODULE_PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b[a-z_][A-Za-z0-9_]*::").expect("a pattern"));

fn unqualified(source: &str) -> String {
    MODULE_PREFIX.replace_all(source, "").into_owned()
}

#[test]
fn today_s_parser_refuses_each_qualified_name_with_p0001() {
    let mut programs: Vec<String> = QUALIFIED
        .iter()
        .map(|form| format!("function main() {{ let x = {form}; }}"))
        .collect();
    programs.extend(
        [
            "function main(out: Stdout) { print(out, text::format(1)); print(out, money::format(2)); }",
            "function main() -> List[Int] { return [numbers::twice(3), twice(3), numbers::bumped(3)]; }",
            "function main() { text::format(1); }",
            "function main() -> Int { return text::LIMIT; }",
            "function f(p: text::Page) {}\nfunction main() {}",
            "function f(s: Size) -> Int { match s { text::Size.Small => { return 1; } _ => { return 0; } } }\nfunction main() {}",
        ]
        .map(str::to_string),
    );
    for program in &programs {
        assert_eq!(
            syntax_code(program),
            Some(Code::UnexpectedToken),
            "today's parser must refuse with P0001:\n{program}"
        );
        assert_eq!(
            syntax_code(&unqualified(program)),
            None,
            "without its module names the program must parse, so the qualified name is what is refused:\n{program}"
        );
    }
}

fn one_file(text: &str) -> [SourceFile; 1] {
    [SourceFile {
        name: "main.pap".to_string(),
        text: text.to_string(),
    }]
}

fn english(text: &str) -> Result<(), Kind> {
    pappaya_english::check(&one_file(text))
        .map(|_| ())
        .map_err(|refusal| refusal.kind)
}

fn procedure(head: &str, step: &str) -> String {
    format!("{head}\n{step}\n\n")
}

fn sentences(said: &[&str]) -> String {
    said.join("\n") + "\n"
}

fn text_module() -> String {
    procedure(FORMAT_HEAD, TEXT_STEP)
}

fn money_module() -> String {
    procedure(FORMAT_HEAD, MONEY_STEP)
}

fn wide_money_module() -> String {
    procedure(WIDE_FORMAT_HEAD, MONEY_STEP)
}

fn numbers_module() -> String {
    procedure(TWICE_HEAD, TWICE_STEP) + &procedure(BUMPED_HEAD, BUMPED_STEP)
}

#[test]
fn today_s_reader_refuses_each_use_sentence_and_quoted_qualified_name_with_a_g_code() {
    let refused = [
        (sentences(&ACCEPTED_MAIN), GCode::G0001),
        (sentences(&REFUSED_MAIN), GCode::G0001),
        (sentences(&LATER_MAIN), GCode::G0001),
        (sentences(&[USE_TEXT]), GCode::G0001),
        (sentences(&[USE_MONEY]), GCode::G0001),
        (text_module() + &sentences(&[USE_TEXT]), GCode::G0001),
        (numbers_module() + &sentences(&[USE_NUMBERS]), GCode::G0001),
        (sentences(&[SAY_TEXT_FORMAT]), GCode::G0003),
        (text_module() + &sentences(&[SAY_TEXT_FORMAT]), GCode::G0003),
        (
            money_module() + &sentences(&[SAY_MONEY_FORMAT]),
            GCode::G0003,
        ),
        (
            numbers_module() + &sentences(&[SAY_NUMBERS_TWICE]),
            GCode::G0003,
        ),
        (
            numbers_module() + &sentences(&[SAY_NUMBERS_BUMPED]),
            GCode::G0003,
        ),
        (
            sentences(&["Let the s be 'text::Size.Small'."]),
            GCode::G0003,
        ),
        (sentences(&["'text::format' using 1."]), GCode::G0001),
    ];
    for (program, code) in &refused {
        assert_eq!(
            english(program),
            Err(Kind::English(*code)),
            "today's reader must refuse with {}:\n{program}",
            code.id()
        );
    }
    for program in [
        text_module() + &sentences(&[SAY_FORMAT]),
        text_module() + &sentences(&["Say the result of 'format' using 1."]),
        numbers_module() + &sentences(&[SAY_TWICE]),
    ] {
        assert_eq!(
            english(&program),
            Ok(()),
            "the same sentence naming a procedure the program defines must be accepted:\n{program}"
        );
    }
}

#[derive(Clone, Default)]
struct Recorded(Rc<RefCell<Vec<u8>>>);

impl Write for Recorded {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn printed(text: &str) -> (u8, String) {
    let stdout = Recorded::default();
    let mut host = SystemHost::with_streams(Vec::new(), io::empty(), stdout.clone(), io::sink());
    let status = run_english(
        &one_file(text),
        &mut host,
        &mut io::sink(),
        &pappaya_check::check,
    );
    drop(host);
    let output = String::from_utf8(stdout.0.take()).expect("the output is UTF-8");
    (status, output)
}

#[test]
fn each_module_s_procedures_run_today_as_the_cases_say_when_one_file_holds_them() {
    for (program, output) in [
        (text_module() + &sentences(&[SAY_FORMAT]), "#1\n"),
        (
            money_module() + &sentences(&["Say the result of format using 2."]),
            "$2\n",
        ),
        (
            wide_money_module() + &sentences(&["Say the result of format using 2 and 3."]),
            "$2\n",
        ),
    ] {
        assert_eq!(printed(&program), (0, output.to_string()), "{program}");
    }
}

#[test]
fn the_module_s_own_twice_wins_inside_it_with_or_without_the_later_built_in() {
    let program = numbers_module()
        + &sentences(&[
            "Say the result of 'twice' using 3.",
            "Say the result of bumped using 3.",
        ]);
    let expected = (0, "4\n4\n".to_string());
    assert_eq!(printed(&program), expected);
    assert_eq!(
        with_later_builtins(&[LATER_TWICE], || printed(&program)),
        expected
    );
    assert_eq!(
        with_later_builtins(&[LATER_TWICE], || printed(&sentences(&[SAY_TWICE]))),
        (0, "6\n".to_string()),
        "the later built-in must be live while the test adds it"
    );
}

#[test]
fn the_accepted_case_s_procedures_say_back_as_written_today() {
    for (module, step) in [(text_module(), TEXT_STEP), (money_module(), MONEY_STEP)] {
        let program = module + &sentences(&[SAY_FORMAT]);
        let strict = pappaya_english::read(&one_file(&program))
            .map(|tree| render(&tree))
            .unwrap_or_else(|refusal| panic!("{program}: {:?}", refusal.kind));
        let tree = parse(&strict).unwrap_or_else(|error| panic!("{strict}: {error:?}"));
        let said = say_back(&tree);
        for line in [FORMAT_HEAD, step] {
            assert!(
                said.iter().any(|spoken| spoken == line),
                "the say-back must hold {line:?}: {said:?}"
            );
        }
    }
}
