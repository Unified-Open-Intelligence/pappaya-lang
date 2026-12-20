mod command;
mod root;
mod spec_part;

use std::sync::LazyLock;

use pappaya_cli::conformance::spec_codes;
use pappaya_diag::rules::{CORE, ENGLISH, Reference, Registry};
use pappaya_english::{GCode, Kind, SourceFile};
use regex::Regex;
use spec_part::{
    Placement, Rendered, cell, command_names, help, read, rendered, said_in, sections,
};

const CORE_CHAPTER: &str = "spec/pappaya-v0.md";
const EDITIONS_DOCUMENT: &str = "spec/editions-v0.md";
const ENGLISH_CHAPTER: &str = "spec/english-v0.md";
const TITLE: &str = "Upgrades";
const BEFORE: &str = "Editions";
const DIAGNOSTIC_CODES: &str = "Diagnostic codes";
const POINT_COLUMNS: [&str; 3] = ["Topic", "Policy", "Today"];
const CASE_COLUMNS: [&str; 4] = ["Case", "Upgrade", "Outcome", "Today"];
const POLICY: &str = "Policy";
const TODAY: &str = "Today";
const APPROVAL_WORK: &str = "approval checks";
const EDITION_WORK: &str = "approval checks and edition enforcement";
const JOURNAL_WORK: &str = "journal migration";
const THIS_TEST: &str = "crates/pappaya-cli/tests/upgrade_rule.rs";
const FROZEN_ROW: &str = "| Frozen |";
const FROZEN_SAY_BACK: &str = "the say-back (E12)";
const LOCK_RECORDS: &str = "The lock then records the person's English, the strict code, the say-back, the model and glossary that produced them, and the source map (E13.3). A change to any of them asks for approval again";
const CASE_COMMANDS: [&str; 2] = ["build", "run"];
const TOTAL_FILE: &str = "total.pap";
const TOTAL_HEADING: &str = "# Totals";
const TOTAL_SENTENCE: &str = "Add up the numbers in numbers.txt and say the total.";
const UNBUILT_WORDS: [&str; 6] = [
    "lock", "locked", "approve", "approval", "approved", "journal",
];
const CITED: [(&str, &str); 2] = [("E12", "**E12 Say-back.**"), ("E13", "**E13 Round trip.**")];

static RULE_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b[SRE][0-9]{1,2}\b").expect("a pattern"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Table {
    Points,
    Cases,
}

impl Table {
    fn columns(self) -> &'static [&'static str] {
        match self {
            Table::Points => &POINT_COLUMNS,
            Table::Cases => &CASE_COLUMNS,
        }
    }

    fn header(self) -> String {
        format!("| {} |", self.columns().join(" | "))
    }

    fn separator(self) -> String {
        format!("|{}", "---|".repeat(self.columns().len()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Problem {
    NoPart,
    PartRepeated,
    PartOutOfPlace,
    Html(String),
    TableOrder(Vec<Vec<String>>),
    NoTable(Table),
    Rows(Table, Vec<String>),
    Cell(&'static str, &'static str, String),
    Paragraphs(Vec<String>),
    Paragraph(usize, String),
    RuleUnresolved(String),
    RuleNotExpected(String),
    RuleMoved(&'static str),
    ReadAsCode(String),
    SayBackNotFrozen,
    LockRecordsOtherInputs,
}

impl Problem {
    fn is(&self, expected: &Problem) -> bool {
        match (self, expected) {
            (Problem::Html(_), Problem::Html(_))
            | (Problem::TableOrder(_), Problem::TableOrder(_))
            | (Problem::Paragraphs(_), Problem::Paragraphs(_)) => true,
            (Problem::Rows(found, _), Problem::Rows(wanted, _)) => found == wanted,
            (Problem::Cell(row, column, _), Problem::Cell(wanted_row, wanted_column, _)) => {
                row == wanted_row && column == wanted_column
            }
            (Problem::Paragraph(at, _), Problem::Paragraph(wanted, _)) => at == wanted,
            _ => self == expected,
        }
    }
}

struct Row {
    name: &'static str,
    cells: Vec<Vec<String>>,
}

impl Row {
    fn texts(&self) -> Vec<String> {
        self.cells
            .iter()
            .map(|sentences| sentences.join(" "))
            .collect()
    }
}

fn said(sentences: &[&str]) -> Vec<String> {
    sentences
        .iter()
        .map(|sentence| sentence.to_string())
        .collect()
}

fn pending(work: &str) -> String {
    format!("not yet enforced: {work}")
}

fn point(name: &'static str, policy: &[&str], work: &str) -> Row {
    Row {
        name,
        cells: vec![said(policy), vec![pending(work)]],
    }
}

fn case(name: &'static str, upgrade: &str, outcome: &str, work: &str) -> Row {
    Row {
        name,
        cells: vec![
            vec![upgrade.to_string()],
            vec![outcome.to_string()],
            vec![pending(work)],
        ],
    }
}

fn points() -> Vec<Row> {
    vec![
        point(
            "Protected inputs",
            &[
                "An approval covers what the lock records: the English, the strict code, the say-back (E12), the model, the glossary and the source map (E13).",
                "A change to any of them, by a person or by an upgrade, needs approval again.",
                "The lock also records the edition it was approved under.",
            ],
            APPROVAL_WORK,
        ),
        point(
            "Approval",
            &[
                "No build runs the translator.",
                "An upgrade keeps an approval only when all six protected inputs are the lock's, byte for byte: the English and the glossary as read, the model and the source map as recorded, and the strict code and the say-back as the newer compiler makes them again, the say-back from the strict code with the recorded source map.",
                "Otherwise the build fails offline, before any code is made, naming each input that differs; a lock in a format the newer compiler cannot read fails the same way, naming the lock.",
                "Within one edition the say-back is frozen, so a newer compiler that says the locked strict code back differently does not support that edition: the build names the say-back and the edition, and approving again does not clear it.",
                "Moving a program to a later edition is opt-in, and what the move changes, the say-back or, through a migration's fix, the strict code, needs approval again; once approved, the build goes on.",
            ],
            EDITION_WORK,
        ),
        point(
            "Journal",
            &[
                "A durable run's journal records each step's identity: its run, its key, its operation and the hash of its arguments.",
                "An older compiler's journal is checked before the run makes any visible effect: output, a file written or an outside action.",
                "It migrates when every recorded step keeps its identity under the new compiler: it moves to the new compiler's format with every identity and result kept, and each recorded result is returned, never acted on again.",
                "If any step's identity changed, the journal is refused, naming the first such step, and is left as it was.",
            ],
            JOURNAL_WORK,
        ),
    ]
}

fn cases() -> Vec<Row> {
    vec![
        case(
            "Approval, kept",
            "`total.pap` built under edition 0 by a newer compiler, with all six protected inputs the lock's, byte for byte",
            "the say-back made again with the recorded source map keeps the chapter `# Totals` and matches the lock's; the approval is kept, the binary is built offline with no translator call and the lock is unchanged",
            APPROVAL_WORK,
        ),
        case(
            "Approval, refused",
            "`total.pap` moved to a later edition whose say-back of the locked strict code differs",
            "the build fails offline, naming the say-back; nothing is built and the lock is unchanged until the new say-back is approved",
            EDITION_WORK,
        ),
        case(
            "Approval, edition broken",
            "`total.pap` built under edition 0 by a newer compiler whose say-back of the locked strict code differs",
            "the build fails offline, naming the say-back and edition 0, which that compiler does not support; nothing is built, the lock is unchanged and approving again does not clear it",
            APPROVAL_WORK,
        ),
        case(
            "Journal, migrated",
            "`log.papx` resumed on its journal by a newer compiler under which the recorded step keeps its run, key, operation and argument hash",
            "the journal migrates and the recorded reply is returned; `append_line` is not called again and `out/log.txt` keeps its one line",
            JOURNAL_WORK,
        ),
        case(
            "Journal, refused",
            "`log.papx` resumed on its journal by a newer compiler that hashes that step's arguments differently",
            "refused before any visible effect, naming the step; `append_line` is not called, and `out/log.txt` and the journal are unchanged",
            JOURNAL_WORK,
        ),
    ]
}

fn paragraphs() -> Vec<Vec<String>> {
    vec![
        vec![
            "An upgrade is a newer compiler used on a program or a run that an older one made.".to_string(),
            "Editions freeze what a program means; this part says what an upgrade does to an approved, locked program and to a durable run's journal.".to_string(),
            "Only a program translated from free English is locked; one in exact English or strict code needs no approval.".to_string(),
            format!(
                "Neither the lock nor the journal exists yet. The cases below specify the tests for {APPROVAL_WORK} and {JOURNAL_WORK}."
            ),
            "These rules cover the translator contract, authority over effects and standard-library operations.".to_string(),
            "A row whose Today cell says \"not yet enforced\" does not hold today; the cell names the work that brings it.".to_string(),
        ],
        vec![
            format!(
                "The cases use `{TOTAL_FILE}`, one chapter headed `{TOTAL_HEADING}` holding the free English `{TOTAL_SENTENCE}`, approved and locked under edition 0; and `log.papx`, a program that adds one line to `out/log.txt` through a test-only `append_line`, stopped once that step's reply is recorded."
            ),
            "A test build stands in for the newer compiler.".to_string(),
        ],
        vec![
            format!(
                "`{THIS_TEST}` reads this part as rendered Markdown, in which HTML is refused, and fails if the part, a table, a row, a cell or a paragraph is missing, hidden, out of place or changed."
            ),
            "It compares the visible text of every cell and paragraph in full, so a rule moved into a link's destination or followed by an exception is caught.".to_string(),
            format!(
                "It also shows what holds today: no command's help mentions a lock, an approval or a journal, and exact English refuses the sentence of `{TOTAL_FILE}`."
            ),
        ],
    ]
}

fn part(text: &str) -> Result<&str, Problem> {
    spec_part::part(text, TITLE, Some(BEFORE), None).map_err(|placement| match placement {
        Placement::Missing => Problem::NoPart,
        Placement::Repeated => Problem::PartRepeated,
        Placement::OutOfPlace => Problem::PartOutOfPlace,
    })
}

fn order_problem(shown: &Rendered) -> Option<Problem> {
    let headers: Vec<Vec<String>> = shown
        .tables
        .iter()
        .map(|rows| rows.first().cloned().unwrap_or_default())
        .collect();
    let wanted = [Table::Points, Table::Cases].map(|table| table.columns());
    (!headers
        .iter()
        .map(|head| head.iter().map(String::as_str).collect::<Vec<_>>())
        .eq(wanted.iter().map(|columns| columns.to_vec())))
    .then_some(Problem::TableOrder(headers))
}

fn table_problems(shown: &Rendered, table: Table, expected: &[Row]) -> Vec<Problem> {
    let Some(rows) = spec_part::rows(shown, table.columns()) else {
        return vec![Problem::NoTable(table)];
    };
    let mut found = Vec::new();
    let names: Vec<String> = rows.iter().map(|row| cell(row, 0).to_string()).collect();
    if !names
        .iter()
        .map(String::as_str)
        .eq(expected.iter().map(|row| row.name))
    {
        found.push(Problem::Rows(table, names));
    }
    for row in rows {
        let Some(want) = expected.iter().find(|want| want.name == cell(row, 0)) else {
            continue;
        };
        for (at, full) in want.texts().iter().enumerate() {
            let shown = cell(row, at + 1);
            if shown != full {
                found.push(Problem::Cell(
                    want.name,
                    table.columns()[at + 1],
                    shown.to_string(),
                ));
            }
        }
    }
    found
}

fn paragraph_problems(shown: &Rendered) -> Vec<Problem> {
    let wanted: Vec<String> = paragraphs()
        .iter()
        .map(|sentences| sentences.join(" "))
        .collect();
    if shown.paragraphs.len() != wanted.len() {
        return vec![Problem::Paragraphs(shown.paragraphs.clone())];
    }
    shown
        .paragraphs
        .iter()
        .zip(&wanted)
        .enumerate()
        .filter(|(_, (shown, wanted))| shown != wanted)
        .map(|(at, (shown, _))| Problem::Paragraph(at, shown.clone()))
        .collect()
}

fn rule_problems(english: &str, section: &str) -> Vec<Problem> {
    let core = read(CORE_CHAPTER);
    let registry = match Registry::read(&[(CORE, &core), (ENGLISH, english)]) {
        Ok(registry) => registry.with_reservations(),
        Err(duplicate) => return vec![Problem::RuleUnresolved(duplicate.to_string())],
    };
    let mut cited: Vec<&str> = RULE_ID
        .find_iter(section)
        .map(|found| found.as_str())
        .collect();
    cited.sort_unstable();
    cited.dedup();
    let mut found = Vec::new();
    for id in cited {
        let reference = Reference {
            source: EDITIONS_DOCUMENT,
            within: Some(CORE),
            text: id,
        };
        if registry.resolve(&reference).is_err() {
            found.push(Problem::RuleUnresolved(id.to_string()));
        }
        match CITED.iter().find(|(known, _)| *known == id) {
            None => found.push(Problem::RuleNotExpected(id.to_string())),
            Some((known, heading)) => {
                let headed = |chapter: &str| chapter.lines().any(|line| line.starts_with(heading));
                if !headed(&core) && !headed(english) {
                    found.push(Problem::RuleMoved(known));
                }
            }
        }
    }
    found
}

fn editions_freeze_the_say_back(text: &str) -> bool {
    sections(text)
        .iter()
        .filter(|(title, _)| title == BEFORE)
        .any(|(_, section)| {
            section
                .lines()
                .any(|line| line.starts_with(FROZEN_ROW) && said_in(line, FROZEN_SAY_BACK))
        })
}

fn spaced(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn english_lock_records_the_protected_inputs(english: &str) -> bool {
    let wanted = spaced(LOCK_RECORDS);
    rendered(english)
        .paragraphs
        .iter()
        .any(|paragraph| spaced(paragraph).contains(&wanted))
}

fn problems(text: &str, english: &str) -> Vec<Problem> {
    let section = match part(text) {
        Ok(section) => section,
        Err(problem) => return vec![problem],
    };
    let shown = rendered(section);
    let mut found: Vec<Problem> = shown.html.iter().cloned().map(Problem::Html).collect();
    found.extend(order_problem(&shown));
    found.extend(table_problems(&shown, Table::Points, &points()));
    found.extend(table_problems(&shown, Table::Cases, &cases()));
    found.extend(paragraph_problems(&shown));
    if !editions_freeze_the_say_back(text) {
        found.push(Problem::SayBackNotFrozen);
    }
    if !english_lock_records_the_protected_inputs(english) {
        found.push(Problem::LockRecordsOtherInputs);
    }
    found.extend(rule_problems(english, section));
    found.extend(
        spec_codes(section)
            .into_iter()
            .map(|(code, rule)| Problem::ReadAsCode(format!("{code} {rule}"))),
    );
    found
}

fn mentions(shown: &str, word: &str) -> bool {
    shown
        .split(|letter: char| !letter.is_alphanumeric())
        .any(|piece| piece.eq_ignore_ascii_case(word))
}

#[test]
fn the_editions_document_states_the_upgrade_rule_with_its_cases() {
    let found = problems(&read(EDITIONS_DOCUMENT), &read(ENGLISH_CHAPTER));
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn no_command_mentions_a_lock_an_approval_or_a_journal_today() {
    let commands = command_names();
    assert!(
        CASE_COMMANDS
            .iter()
            .all(|wanted| commands.iter().any(|name| name == wanted)),
        "{commands:?}"
    );
    let every = std::iter::once(Vec::new()).chain(commands.iter().map(|name| vec![name.as_str()]));
    for words in every {
        let shown = help(&words);
        let named: Vec<&str> = UNBUILT_WORDS
            .iter()
            .copied()
            .filter(|word| mentions(&shown, word))
            .collect();
        assert!(
            named.is_empty(),
            "`pappaya {} --help` mentions {named:?}: bring the Upgrades part's Today cells up to date\n{shown}",
            words.join(" ")
        );
    }
}

#[test]
fn the_program_of_the_approval_cases_is_free_english_today() {
    let read = pappaya_english::check(&[SourceFile {
        name: TOTAL_FILE.to_string(),
        text: format!("{TOTAL_HEADING}\n{TOTAL_SENTENCE}\n"),
    }]);
    assert_eq!(
        read.map(|_| ()).map_err(|refusal| refusal.kind),
        Err(Kind::English(GCode::G0001)),
        "exact English must refuse the sentence the approval cases lock"
    );
}

#[test]
fn a_word_is_mentioned_only_whole() {
    assert!(mentions("Write the Lock file", "lock"));
    assert!(mentions("--journal=out", "journal"));
    assert!(!mentions("a block of code", "lock"));
    assert!(!mentions("journals", "journal"));
}

#[test]
fn only_visible_text_is_read() {
    let shown = rendered(
        "Kept [here](<Hidden in a destination.>) and ![alt words](a.png) `code`\nend.\n\n| A |\n|---|\n| **bold** [b](<gone>) |\n",
    );
    assert_eq!(shown.paragraphs, ["Kept here and  `code` end."]);
    assert_eq!(shown.tables, [vec![vec!["A"], vec!["bold b"]]]);
    assert!(shown.html.is_empty());
}

fn changed(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the mutation cannot find {from:?}");
    text.replacen(from, to, 1)
}

fn in_part(text: &str, from: &str, to: &str) -> String {
    let section = part(text).expect("the part");
    assert!(
        section.contains(from),
        "the mutation cannot find {from:?} in the part"
    );
    text.replacen(section, &section.replacen(from, to, 1), 1)
}

fn line_in_part<'t>(text: &'t str, start: &str) -> &'t str {
    let section = part(text).expect("the part");
    section
        .lines()
        .find(|line| line.starts_with(start))
        .unwrap_or_else(|| panic!("no line starts with {start:?}"))
}

fn row_line<'t>(text: &'t str, name: &str) -> &'t str {
    line_in_part(text, &format!("| {name} |"))
}

fn row_with_today(line: &str, today: &str) -> String {
    let kept = line
        .trim_end()
        .strip_suffix(" |")
        .and_then(|rest| rest.rsplit_once(" | "))
        .map(|(kept, _)| kept)
        .expect("a row with a Today cell");
    format!("{kept} | {today} |")
}

fn table_block(text: &str, table: Table, rows: &[Row]) -> String {
    let mut lines = vec![table.header(), table.separator()];
    lines.extend(rows.iter().map(|row| row_line(text, row.name).to_string()));
    lines.join("\n")
}

fn generated(text: &str, table: Table, row: &Row) -> Vec<(String, String, Problem)> {
    let line = row_line(text, row.name).to_string();
    let mut mutants = vec![
        (
            format!("the row {} deleted", row.name),
            changed(text, &format!("{line}\n"), ""),
            Problem::Rows(table, Vec::new()),
        ),
        (
            format!("the row {} marked enforced", row.name),
            changed(text, &line, &row_with_today(&line, "enforced")),
            Problem::Cell(row.name, TODAY, String::new()),
        ),
    ];
    for (at, (sentences, full)) in row.cells.iter().zip(row.texts()).enumerate() {
        let column = table.columns()[at + 1];
        mutants.push((
            format!("the {column} cell of {} given more words", row.name),
            changed(
                text,
                &line,
                &line.replacen(&format!("| {full} |"), &format!("| {full}, or later |"), 1),
            ),
            Problem::Cell(row.name, column, String::new()),
        ));
        if sentences.len() > 1 {
            for sentence in sentences {
                mutants.push((
                    format!("{sentence:?} dropped from {}", row.name),
                    changed(text, &line, &line.replacen(sentence.as_str(), "", 1)),
                    Problem::Cell(row.name, column, String::new()),
                ));
            }
        }
    }
    mutants
}

type Mutant = (String, String, String, Problem);

fn text_mutant(name: &str, text: String, english: &str, expected: Problem) -> Mutant {
    (name.to_string(), text, english.to_string(), expected)
}

fn named_mutants(text: &str, english: &str) -> Vec<Mutant> {
    let section = part(text).expect("the part").to_string();
    let without_part = text.replacen(&section, "", 1);
    let protected = row_line(text, "Protected inputs").to_string();
    let approval = row_line(text, "Approval").to_string();
    let journal = row_line(text, "Journal").to_string();
    let kept = row_line(text, "Approval, kept").to_string();
    let refused = row_line(text, "Approval, refused").to_string();
    let journal_refused = row_line(text, "Journal, refused").to_string();
    let closing = line_in_part(text, &format!("`{THIS_TEST}`")).to_string();
    let points_block = table_block(text, Table::Points, &points());
    let cases_block = table_block(text, Table::Cases, &cases());
    let opening = paragraphs().swap_remove(0);
    let first_sentence = &opening[0];
    let where_built = &opening[3];
    let approval_policy = points().swap_remove(1).cells.swap_remove(0);
    let no_blessing = &approval_policy[3];
    let last_policy = approval_policy.last().expect("an Approval policy");
    let frozen = sections(text)
        .into_iter()
        .find(|(title, _)| title == BEFORE)
        .and_then(|(_, editions)| editions.lines().find(|line| line.starts_with(FROZEN_ROW)))
        .expect("the Editions part's Frozen row")
        .to_string();
    let swapped = section
        .replacen(&points_block, "\u{0}", 1)
        .replacen(&cases_block, &points_block, 1)
        .replacen('\u{0}', &cases_block, 1);
    vec![
        text_mutant("the part deleted", without_part.clone(), english, Problem::NoPart),
        text_mutant(
            "the part given twice",
            text.replacen(&section, &format!("{section}{section}"), 1),
            english,
            Problem::PartRepeated,
        ),
        text_mutant(
            "the part hidden in an HTML comment",
            text.replacen(&section, &format!("<!--\n{section}-->\n\n"), 1),
            english,
            Problem::NoPart,
        ),
        text_mutant(
            "the part moved before the Editions",
            changed(
                &without_part,
                &format!("## {BEFORE}\n"),
                &format!("{section}## {BEFORE}\n"),
            ),
            english,
            Problem::PartOutOfPlace,
        ),
        text_mutant(
            "the Diagnostic codes put after the part",
            format!("{}\n\n## {DIAGNOSTIC_CODES}\n", text.trim_end()),
            english,
            Problem::PartOutOfPlace,
        ),
        text_mutant(
            "the two tables swapped",
            text.replacen(&section, &swapped, 1),
            english,
            Problem::TableOrder(Vec::new()),
        ),
        text_mutant(
            "the points header changed",
            in_part(text, &Table::Points.header(), "| Topic | Rule | Today |"),
            english,
            Problem::NoTable(Table::Points),
        ),
        text_mutant(
            "the points header read as a row of the code table",
            in_part(text, &Table::Points.header(), "| Point | Policy | Today |"),
            english,
            Problem::ReadAsCode("Point Policy".into()),
        ),
        text_mutant(
            "the cases header changed",
            in_part(text, &Table::Cases.header(), "| Case | Upgrade | Today |"),
            english,
            Problem::NoTable(Table::Cases),
        ),
        text_mutant(
            "the cases table hidden in an HTML comment",
            changed(text, &cases_block, &format!("<!--\n{cases_block}\n-->")),
            english,
            Problem::NoTable(Table::Cases),
        ),
        text_mutant(
            "a case hidden in an HTML comment",
            changed(text, &refused, &format!("<!-- {refused} -->")),
            english,
            Problem::Rows(Table::Cases, Vec::new()),
        ),
        text_mutant(
            "a sentence hidden in an HTML comment",
            in_part(text, first_sentence, &format!("<!-- {first_sentence} -->")),
            english,
            Problem::Html(String::new()),
        ),
        text_mutant(
            "the closing paragraph moved into a code block",
            changed(text, &closing, &format!("```\n{closing}\n```")),
            english,
            Problem::Paragraphs(Vec::new()),
        ),
        text_mutant(
            "the rule that approving again does not clear a broken edition moved into a link's destination",
            changed(
                text,
                &approval,
                &approval.replacen(
                    no_blessing.as_str(),
                    &format!("[Approval changes](<{no_blessing}>)"),
                    1,
                ),
            ),
            english,
            Problem::Cell("Approval", POLICY, String::new()),
        ),
        text_mutant(
            "a sentence of the opening moved into a link's destination",
            in_part(
                text,
                where_built,
                &format!("[Where the work lands](<{where_built}>)"),
            ),
            english,
            Problem::Paragraph(0, String::new()),
        ),
        text_mutant(
            "a contradictory exception appended to the Approval policy",
            changed(
                text,
                &approval,
                &approval.replacen(
                    &format!("{last_policy} |"),
                    &format!(
                        "{last_policy} Within one edition, approving again also accepts a changed say-back. |"
                    ),
                    1,
                ),
            ),
            english,
            Problem::Cell("Approval", POLICY, String::new()),
        ),
        text_mutant(
            "an exception appended to the opening paragraph",
            in_part(
                text,
                first_sentence,
                &format!("{first_sentence} A patch release is never an upgrade."),
            ),
            english,
            Problem::Paragraph(0, String::new()),
        ),
        text_mutant(
            "two points swapped",
            changed(
                text,
                &format!("{protected}\n{approval}"),
                &format!("{approval}\n{protected}"),
            ),
            english,
            Problem::Rows(Table::Points, Vec::new()),
        ),
        text_mutant(
            "two cases swapped",
            changed(
                text,
                &format!("{kept}\n{refused}"),
                &format!("{refused}\n{kept}"),
            ),
            english,
            Problem::Rows(Table::Cases, Vec::new()),
        ),
        text_mutant(
            "a sixth case",
            changed(
                text,
                &format!("{journal_refused}\n"),
                &format!(
                    "{journal_refused}\n| Journal, rewritten | any journal | it is rewritten | {} |\n",
                    pending(JOURNAL_WORK)
                ),
            ),
            english,
            Problem::Rows(Table::Cases, Vec::new()),
        ),
        text_mutant(
            "a point without its Today cell",
            changed(
                text,
                &approval,
                approval
                    .trim_end()
                    .strip_suffix(&format!(" {} |", pending(EDITION_WORK)))
                    .expect("the Approval row ends with its Today cell"),
            ),
            english,
            Problem::Cell("Approval", TODAY, String::new()),
        ),
        text_mutant(
            "a journal case given the approval work",
            changed(
                text,
                &journal_refused,
                &row_with_today(&journal_refused, &pending(APPROVAL_WORK)),
            ),
            english,
            Problem::Cell("Journal, refused", TODAY, String::new()),
        ),
        text_mutant(
            "a protected input dropped",
            changed(text, &protected, &protected.replacen("the model, ", "", 1)),
            english,
            Problem::Cell("Protected inputs", POLICY, String::new()),
        ),
        text_mutant(
            "the approval kept on the strict code and say-back alone",
            changed(
                text,
                &approval,
                &approval.replacen("all six protected inputs", "the strict code and the say-back", 1),
            ),
            english,
            Problem::Cell("Approval", POLICY, String::new()),
        ),
        text_mutant(
            "the say-back made without the recorded source map",
            changed(
                text,
                &approval,
                &approval.replacen(", the say-back from the strict code with the recorded source map.", ".", 1),
            ),
            english,
            Problem::Cell("Approval", POLICY, String::new()),
        ),
        text_mutant(
            "the refused build no longer offline",
            changed(text, &approval, &approval.replacen("fails offline", "fails", 1)),
            english,
            Problem::Cell("Approval", POLICY, String::new()),
        ),
        text_mutant(
            "the journal checked after an effect",
            changed(
                text,
                &journal,
                &journal.replacen("before the run makes", "after the run makes", 1),
            ),
            english,
            Problem::Cell("Journal", POLICY, String::new()),
        ),
        text_mutant(
            "the argument hash dropped from a step's identity",
            changed(
                text,
                &journal,
                &journal.replacen(
                    "its key, its operation and the hash of its arguments",
                    "its key and its operation",
                    1,
                ),
            ),
            english,
            Problem::Cell("Journal", POLICY, String::new()),
        ),
        text_mutant(
            "the kept case without its chapter",
            changed(text, &kept, &kept.replacen(" keeps the chapter `# Totals` and", "", 1)),
            english,
            Problem::Cell("Approval, kept", "Outcome", String::new()),
        ),
        text_mutant(
            "a rule cited under another number",
            changed(text, &protected, &protected.replacen("(E12)", "(E14)", 1)),
            english,
            Problem::RuleNotExpected("E14".into()),
        ),
        text_mutant(
            "a reserved rule cited",
            changed(text, &protected, &protected.replacen("(E12)", "(R13)", 1)),
            english,
            Problem::RuleUnresolved("R13".into()),
        ),
        (
            "a cited rule renamed".into(),
            text.to_string(),
            changed(english, "**E12 Say-back.**", "**E12 Saying back.**"),
            Problem::RuleMoved("E12"),
        ),
        text_mutant(
            "the say-back no longer frozen by the Editions part",
            changed(text, &frozen, &frozen.replacen("the say-back (E12), ", "", 1)),
            english,
            Problem::SayBackNotFrozen,
        ),
        (
            "the English chapter's lock recording other inputs".into(),
            text.to_string(),
            changed(
                english,
                LOCK_RECORDS,
                &LOCK_RECORDS.replacen("the model and glossary", "the model", 1),
            ),
            Problem::LockRecordsOtherInputs,
        ),
        (
            "the English chapter's lock list hidden in a link's destination".into(),
            text.to_string(),
            changed(
                english,
                LOCK_RECORDS,
                &format!("[The lock's record](<{LOCK_RECORDS}>)"),
            ),
            Problem::LockRecordsOtherInputs,
        ),
    ]
}

fn mutants(text: &str, english: &str) -> Vec<Mutant> {
    let mut mutants = named_mutants(text, english);
    for (table, rows) in [(Table::Points, points()), (Table::Cases, cases())] {
        for row in &rows {
            mutants.extend(
                generated(text, table, row)
                    .into_iter()
                    .map(|(name, mutant, expected)| text_mutant(&name, mutant, english, expected)),
            );
        }
    }
    for (at, sentences) in paragraphs().iter().enumerate() {
        for sentence in sentences {
            mutants.push(text_mutant(
                &format!("{sentence:?} dropped"),
                in_part(text, sentence, ""),
                english,
                Problem::Paragraph(at, String::new()),
            ));
        }
    }
    mutants
}

#[test]
fn the_spec_test_fails_when_the_rule_or_a_case_goes_hides_or_drifts() {
    let text = read(EDITIONS_DOCUMENT);
    let english = read(ENGLISH_CHAPTER);
    assert_eq!(problems(&text, &english), []);
    for (name, mutant, mutant_english, expected) in mutants(&text, &english) {
        assert!(
            mutant != text || mutant_english != english,
            "the mutation {name} changed nothing"
        );
        let found = problems(&mutant, &mutant_english);
        assert!(
            found.iter().any(|problem| problem.is(&expected)),
            "the spec test misses the mutation: {name}\nexpected {expected:?}\nfound {found:#?}"
        );
    }
}
