mod spans;
use std::collections::BTreeSet;

use pappaya_check::resolved::Stmt;
use pappaya_diag::Span;
use pappaya_english::{Origins, SourceFile, StrictCode, Where, check, read};
use pappaya_rust::map::SourceMap;
use pappaya_rust::{Reported, lower_reported, shim};
use pappaya_syntax::ast::{self, Item};

const TICKET: &[(&str, &str)] = &[(
    "main.pap",
    "Let the xs be a list of 4.\nLet 'out_0' be 1.\nSay the item at position 'out_0' in the xs.\n",
)];

const FOLDER: &[(&str, &str)] = &[
    (
        "main.pap",
        "Ask \"Name?\" and call the answer the name.\nGreet using the name.\nShow using 2.\n",
    ),
    (
        "helper.pap",
        "To greet using name (text):\n\
         1. Say \"Hello, \" followed by the name.\n\
         2. Ask \"Again?\" and call the answer the reply.\n\
         3. Say the reply on standard error.\n\
         \n\
         To show using count (number):\n\
         1. If the count is 0, stop.\n\
         2. Say the count.\n",
    ),
];

const UNTITLED: &[(&str, &str)] = &[(
    "main.pap",
    "Each tone is one of: low or high.\n\
     Each pair has: left (number) and right (number).\n\
     The limit is 3.\n\
     \n\
     To check using count (number):\n\
     1. Ask \"Ready?\" and call the answer the reply.\n\
     2. Say the reply.\n\
     3. If the count is more than 2, say the count.\n\
     \n\
     # Steps\n\
     \n\
     Let the tone be low.\n\
     Ask \"Name?\" and call the answer the name.\n\
     Check using the limit.\n\
     Say the name.\n",
)];

const PROGRAMS: [(&str, &[(&str, &str)]); 3] = [
    ("ticket", TICKET),
    ("folder", FOLDER),
    ("untitled", UNTITLED),
];

fn fixture(files: &[(&str, &str)]) -> Vec<SourceFile> {
    files
        .iter()
        .map(|(name, text)| SourceFile {
            name: name.to_string(),
            text: text.to_string(),
        })
        .collect()
}

fn mapped(files: &[SourceFile]) -> Option<(ast::Program, Origins)> {
    let program = read(files).ok()?;
    let origins = Origins::read(files);
    Some((program, origins))
}

fn said(origins: &Origins, span: Span) -> String {
    origins.of(span).map_or_else(
        || "-".to_string(),
        |said| Where::Sentence(said.place.clone()).to_string(),
    )
}

fn item_origins(files: &[(&str, &str)]) -> Vec<String> {
    let (program, origins) = mapped(&fixture(files)).expect("the program maps");
    let mut rows = Vec::new();
    for item in &program.items {
        match item {
            Item::Struct(record) => rows.push(format!(
                "struct {}: {}",
                record.name.text,
                said(&origins, record.span)
            )),
            Item::Enum(choice) => rows.push(format!(
                "enum {}: {}",
                choice.name.text,
                said(&origins, choice.span)
            )),
            Item::Const(constant) => rows.push(format!(
                "const {}: {}",
                constant.name.text,
                said(&origins, constant.span)
            )),
            Item::Function(function) => {
                let name = &function.name.text;
                rows.push(format!("fn {name}: {}", said(&origins, function.span)));
                for param in &function.params {
                    rows.push(format!(
                        "fn {name} parameter {}: {}",
                        param.name.text,
                        said(&origins, param.span)
                    ));
                }
                for (number, statement) in function.body.stmts.iter().enumerate() {
                    rows.push(format!(
                        "fn {name} statement {}: {}",
                        number + 1,
                        said(&origins, statement.span)
                    ));
                }
            }
        }
    }
    rows
}

#[test]
fn each_strict_item_takes_the_place_of_the_sentence_that_wrote_it() {
    assert_eq!(
        item_origins(TICKET),
        [
            "fn main: main.pap, sentence 1 (main.pap:1:1)",
            "fn main parameter out_1: main.pap, sentence 1 (main.pap:1:1)",
            "fn main statement 1: main.pap, sentence 1 (main.pap:1:1)",
            "fn main statement 2: main.pap, sentence 2 (main.pap:2:1)",
            "fn main statement 3: main.pap, sentence 3 (main.pap:3:1)",
        ]
    );
    assert_eq!(
        item_origins(FOLDER),
        [
            "fn greet: helper.pap, sentence 1 (helper.pap:1:1)",
            "fn greet parameter in_0: helper.pap, sentence 1 (helper.pap:1:1)",
            "fn greet parameter out_0: helper.pap, sentence 1 (helper.pap:1:1)",
            "fn greet parameter err_0: helper.pap, sentence 1 (helper.pap:1:1)",
            "fn greet parameter name: helper.pap, sentence 1 (helper.pap:1:1)",
            "fn greet statement 1: helper.pap, sentence 2 (helper.pap:2:1)",
            "fn greet statement 2: helper.pap, sentence 3 (helper.pap:3:1)",
            "fn greet statement 3: helper.pap, sentence 3 (helper.pap:3:1)",
            "fn greet statement 4: helper.pap, sentence 4 (helper.pap:4:1)",
            "fn greet statement 5: helper.pap, sentence 1 (helper.pap:1:1)",
            "fn show: helper.pap, sentence 5 (helper.pap:6:1)",
            "fn show parameter out_0: helper.pap, sentence 5 (helper.pap:6:1)",
            "fn show parameter count: helper.pap, sentence 5 (helper.pap:6:1)",
            "fn show statement 1: helper.pap, sentence 6 (helper.pap:7:1)",
            "fn show statement 2: helper.pap, sentence 7 (helper.pap:8:1)",
            "fn answer_0: main.pap, sentence 1 (main.pap:1:1)",
            "fn answer_0 parameter in_0: main.pap, sentence 1 (main.pap:1:1)",
            "fn answer_0 statement 1: main.pap, sentence 1 (main.pap:1:1)",
            "fn main: main.pap, sentence 1 (main.pap:1:1)",
            "fn main parameter in_0: main.pap, sentence 1 (main.pap:1:1)",
            "fn main parameter out_0: main.pap, sentence 1 (main.pap:1:1)",
            "fn main parameter err_0: main.pap, sentence 1 (main.pap:1:1)",
            "fn main statement 1: main.pap, sentence 1 (main.pap:1:1)",
            "fn main statement 2: main.pap, sentence 1 (main.pap:1:1)",
            "fn main statement 3: main.pap, sentence 2 (main.pap:2:1)",
            "fn main statement 4: main.pap, sentence 3 (main.pap:3:1)",
            "fn main statement 5: main.pap, sentence 3 (main.pap:3:1)",
        ]
    );
    assert_eq!(
        item_origins(UNTITLED),
        [
            "enum Tone: main.pap, sentence 1 (main.pap:1:1)",
            "struct Pair: main.pap, sentence 2 (main.pap:2:1)",
            "const Limit: main.pap, sentence 3 (main.pap:3:1)",
            "fn check: main.pap, sentence 4 (main.pap:5:1)",
            "fn check parameter in_0: main.pap, sentence 4 (main.pap:5:1)",
            "fn check parameter out_0: main.pap, sentence 4 (main.pap:5:1)",
            "fn check parameter count: main.pap, sentence 4 (main.pap:5:1)",
            "fn check statement 1: main.pap, sentence 5 (main.pap:6:1)",
            "fn check statement 2: main.pap, sentence 5 (main.pap:6:1)",
            "fn check statement 3: main.pap, sentence 6 (main.pap:7:1)",
            "fn check statement 4: main.pap, sentence 7 (main.pap:8:1)",
            "fn check statement 5: main.pap, sentence 4 (main.pap:5:1)",
            "fn answer_0: main.pap, sentence 5 (main.pap:6:1)",
            "fn answer_0 parameter in_0: main.pap, sentence 5 (main.pap:6:1)",
            "fn answer_0 statement 1: main.pap, sentence 5 (main.pap:6:1)",
            "fn main: chapter Steps, sentence 1 (main.pap:12:1)",
            "fn main parameter in_0: chapter Steps, sentence 1 (main.pap:12:1)",
            "fn main parameter out_0: chapter Steps, sentence 1 (main.pap:12:1)",
            "fn main statement 1: chapter Steps, sentence 1 (main.pap:12:1)",
            "fn main statement 2: chapter Steps, sentence 2 (main.pap:13:1)",
            "fn main statement 3: chapter Steps, sentence 2 (main.pap:13:1)",
            "fn main statement 4: chapter Steps, sentence 3 (main.pap:14:1)",
            "fn main statement 5: chapter Steps, sentence 4 (main.pap:15:1)",
            "fn main statement 6: chapter Steps, sentence 4 (main.pap:15:1)",
        ]
    );
}

fn strict_rows(strict: &StrictCode) -> Vec<String> {
    let program = &strict.program;
    let mut rows: Vec<String> = Vec::new();
    for record in program.records() {
        if let Some(span) = record.span {
            rows.push(format!(
                "struct {}: {}",
                record.name,
                said(&strict.origins, span)
            ));
        }
    }
    for choice in program.choices() {
        if let Some(span) = choice.span {
            rows.push(format!(
                "enum {}: {}",
                choice.name,
                said(&strict.origins, span)
            ));
        }
    }
    for function in program.functions() {
        let name = &function.name;
        rows.push(format!(
            "fn {name}: {}",
            said(&strict.origins, function.span)
        ));
        for (number, statement) in function.body.statements.iter().enumerate() {
            rows.push(format!(
                "fn {name} statement {}: {}",
                number + 1,
                said(&strict.origins, statement_span(statement))
            ));
        }
    }
    rows.sort();
    rows
}

fn statement_span(statement: &Stmt) -> Span {
    match statement {
        Stmt::Let { value, .. } | Stmt::Assign { value, .. } | Stmt::Expr(value) => value.span,
        Stmt::Return { span, .. } => *span,
        Stmt::If { arms, .. } => arms[0].0.span,
        Stmt::While { condition, .. } => condition.span,
        Stmt::For { list, .. } => list.span,
        Stmt::Match { scrutinee, .. } => scrutinee.span,
    }
}

fn strict_code(files: &[(&str, &str)]) -> StrictCode {
    check(&fixture(files))
        .unwrap_or_else(|refusal| panic!("{refusal}"))
        .in_strict_code()
}

#[test]
fn the_strict_code_keeps_the_place_of_each_item_and_statement() {
    for (name, files) in PROGRAMS {
        let mapped: Vec<String> = item_origins(files)
            .into_iter()
            .filter(|row| !row.contains(" parameter ") && !row.starts_with("const "))
            .collect();
        let mut mapped = mapped;
        mapped.sort();
        assert_eq!(strict_rows(&strict_code(files)), mapped, "{name}");
    }
}

const BRANCHES: &[(&str, &str)] = &[(
    "main.pap",
    "Let the n be 7.\n\
     If the n is 3, say \"three\".\n\
     Otherwise, if the n is 5, say \"five\".\n\
     Otherwise, say \"other\".\n\
     Depending on the n:\n\
     1. If it is 3, say \"three\".\n\
     2. If it is 5, say \"five\".\n\
     3. Otherwise, say \"other\".\n",
)];

const BRANCH_STEPS: &[(&str, &str)] = &[(
    "main.pap",
    "Let the n be 7.\n\
     If the n is 3:\n\
     1. Say \"three\".\n\
     2. Say \"again\".\n\
     Otherwise, if the n is 5:\n\
     1. Say \"five\".\n\
     2. Say \"again\".\n\
     Otherwise:\n\
     1. Say \"other\".\n\
     2. Say \"again\".\n\
     Depending on the n:\n\
     1. If it is 3:\n\
     1.1. Say \"three\".\n\
     1.2. Say \"again\".\n\
     2. Otherwise:\n\
     2.1. Say \"other\".\n\
     2.2. Say \"again\".\n",
)];

fn headers_and_first_steps(files: &[(&str, &str)]) -> Vec<String> {
    let (strict, lines) = rust_lines(files);
    let is_header = |line: &str| line.starts_with("} else") || line.ends_with("=> {");
    lines
        .iter()
        .enumerate()
        .filter(|(at, (line, _))| {
            is_header(line)
                || at
                    .checked_sub(1)
                    .is_some_and(|before| is_header(&lines[before].0))
        })
        .map(|(_, (line, span))| {
            let shown = if is_header(line) {
                line
            } else {
                "its first step"
            };
            format!(
                "{shown}  {}",
                span.map_or("-".to_string(), |span| said(&strict.origins, span))
            )
        })
        .collect()
}

fn rust_lines(files: &[(&str, &str)]) -> (StrictCode, Vec<(String, Option<Span>)>) {
    let strict = strict_code(files);
    let lowered = lower_reported(
        &strict.program,
        "main.pap",
        Reported::AtSentences {
            origins: &strict.origins,
            shown: str::to_string,
        },
    );
    let map = SourceMap::parse(&lowered.map.render()).expect("the map reads back");
    assert_eq!(map, lowered.map);
    let lines = (1..)
        .zip(lowered.rust.lines())
        .map(|(number, line)| (line.trim().to_string(), map.origin(number)))
        .collect();
    (strict, lines)
}

#[test]
fn each_else_and_each_arm_header_takes_the_sentence_that_wrote_its_branch() {
    assert_eq!(
        headers_and_first_steps(BRANCHES),
        [
            "} else if n == 5_i64 {  main.pap, sentence 3 (main.pap:3:1)",
            "its first step  main.pap, sentence 3 (main.pap:3:1)",
            "} else {  main.pap, sentence 4 (main.pap:4:1)",
            "its first step  main.pap, sentence 4 (main.pap:4:1)",
            "3_i64 => {  main.pap, sentence 6 (main.pap:6:1)",
            "its first step  main.pap, sentence 6 (main.pap:6:1)",
            "5_i64 => {  main.pap, sentence 7 (main.pap:7:1)",
            "its first step  main.pap, sentence 7 (main.pap:7:1)",
            "_ => {  main.pap, sentence 8 (main.pap:8:1)",
            "its first step  main.pap, sentence 8 (main.pap:8:1)",
        ]
    );
    assert_eq!(
        headers_and_first_steps(BRANCH_STEPS),
        [
            "} else if n == 5_i64 {  main.pap, sentence 5 (main.pap:5:1)",
            "its first step  main.pap, sentence 6 (main.pap:6:1)",
            "} else {  main.pap, sentence 8 (main.pap:8:1)",
            "its first step  main.pap, sentence 9 (main.pap:9:1)",
            "3_i64 => {  main.pap, sentence 12 (main.pap:12:1)",
            "its first step  main.pap, sentence 13 (main.pap:13:1)",
            "_ => {  main.pap, sentence 15 (main.pap:15:1)",
            "its first step  main.pap, sentence 16 (main.pap:16:1)",
        ]
    );
}

#[test]
fn the_rust_map_reads_back_and_reaches_the_places_the_strict_code_names() {
    for (name, files) in PROGRAMS
        .into_iter()
        .chain([("branches", BRANCHES), ("branch steps", BRANCH_STEPS)])
    {
        let (strict, lines) = rust_lines(files);
        let reached: BTreeSet<String> = lines
            .iter()
            .filter_map(|(_, span)| *span)
            .map(|span| said(&strict.origins, span))
            .collect();
        let named: BTreeSet<String> = spans::every_span_of(&strict.program)
            .into_iter()
            .map(|span| said(&strict.origins, span))
            .collect();
        assert_eq!(reached, named, "{name}");
        assert!(!named.contains("-"), "{name}");
    }
}

fn added_return(files: &[(&str, &str)]) -> String {
    let strict = strict_code(files);
    let main = strict.program.function(strict.program.main());
    let last = main.body.statements.last().expect("main returns");
    assert!(matches!(last, Stmt::Return { .. }), "{last:?}");
    said(&strict.origins, statement_span(last))
}

#[test]
fn an_added_return_in_main_takes_the_main_files_last_statement_in_source_order() {
    let final_otherwise = [(
        "main.pap",
        "Ask \"Name?\" and call the answer the name.\n\
         If the name is \"a\", say 1.\n\
         Otherwise, say 2.\n",
    )];
    let final_step = [(
        "main.pap",
        "Ask \"Name?\" and call the answer the name.\n\
         If the name is \"a\":\n\
         1. Say 1.\n\
         2. Say 2.\n",
    )];
    assert_eq!(
        added_return(&final_otherwise),
        "main.pap, sentence 3 (main.pap:3:1)"
    );
    assert_eq!(
        added_return(&final_step),
        "main.pap, sentence 4 (main.pap:4:1)"
    );
}

fn unwritten(files: &[(&str, &str)]) -> Vec<String> {
    let files = fixture(files);
    let mapped = read(&files).expect("the program maps");
    let strict = check(&files).expect("the core accepts it").in_strict_code();
    let origins = &strict.origins;
    assert_eq!(&Origins::read(&files), origins);
    let main = strict.program.function(strict.program.main());
    assert_eq!(origins.of(main.span), None);
    let Some(Item::Function(mapped_main)) = mapped.items.last() else {
        panic!("main comes last");
    };
    assert_eq!(origins.of(mapped_main.span), None);
    strict
        .program
        .functions()
        .iter()
        .filter(|function| function.name != "main")
        .map(|function| format!("fn {}: {}", function.name, said(origins, function.span)))
        .collect()
}

#[test]
fn an_unwritten_main_names_no_sentence_and_the_other_files_keep_their_chapters() {
    assert_eq!(unwritten(&[("main.pap", "")]), Vec::<String>::new());
    assert_eq!(
        unwritten(&[("main.pap", "# Steps\n")]),
        Vec::<String>::new()
    );
    assert_eq!(
        unwritten(&[
            ("main.pap", ""),
            ("helper.pap", "# Greeting\n\nTo greet:\n1. Say \"hello\".\n"),
        ]),
        vec!["fn greet: chapter Greeting, sentence 1 (helper.pap:3:1)".to_string()]
    );
}

const SCAFFOLDING: [(u32, &str); 4] = [
    (1, "#![forbid(unsafe_code)]"),
    (2, "#![recursion_limit = \""),
    (3, "use ::pappaya_rt as rt_;"),
    (4, ""),
];

const ENTRY_POINT: &str = "pub fn start_() -> ::std::process::ExitCode {";

const SHIM: &str = "#![forbid(unsafe_code)]\nfn main() -> ::std::process::ExitCode {\n    pappaya_program::start_()\n}\n";

fn scaffolding_at(number: u32) -> Option<&'static str> {
    SCAFFOLDING
        .iter()
        .find(|(at, _)| *at == number)
        .map(|(_, text)| *text)
}

#[test]
fn every_rust_line_has_a_sentence_but_the_lines_of_the_pinned_scaffolding() {
    assert_eq!(shim(), SHIM);
    for (name, files) in PROGRAMS {
        let strict = check(&fixture(files))
            .unwrap_or_else(|refusal| panic!("{name}: {refusal}"))
            .in_strict_code();
        let lowered = lower_reported(
            &strict.program,
            "main.pap",
            Reported::AtSentences {
                origins: &strict.origins,
                shown: str::to_string,
            },
        );
        let entry = (1..)
            .zip(lowered.rust.lines())
            .find(|(_, line)| *line == ENTRY_POINT)
            .map(|(number, _)| number)
            .expect("the entry point");
        for (number, line) in (1..).zip(lowered.rust.lines()) {
            let scaffolding = scaffolding_at(number).or((number >= entry).then_some(line));
            match (scaffolding, lowered.map.origin(number)) {
                (Some(text), None) => assert!(
                    if text.is_empty() {
                        line.is_empty()
                    } else {
                        line.starts_with(text)
                    },
                    "{name}: scaffolding line {number} is {line:?}"
                ),
                (Some(_), Some(span)) => {
                    panic!("{name}: scaffolding line {number} is given {span:?}: {line}")
                }
                (None, None) => panic!("{name}: line {number} is marked -: {line}"),
                (None, Some(span)) => assert!(
                    strict.origins.of(span).is_some(),
                    "{name}: line {number} has no sentence: {line}"
                ),
            }
        }
    }
}

type Words = ((u32, u32), (u32, u32));

const ENDINGS: &[(&str, &str)] = &[(
    "main.pap",
    "Let the total be 5.\n\
     To show using count (number):\n\
     1. Say the count\n\
     \x20  plus the total .\n\
     2. Say \"done\"\n\
     3. \n\
     \n\
     Say the total\n",
)];

#[test]
fn each_sentence_ends_just_after_its_last_character() {
    let origins = Origins::read(&fixture(ENDINGS));
    let starts: Vec<(u32, u32)> = origins
        .said()
        .iter()
        .map(|said| (said.place.line, said.place.col))
        .collect();
    let ends: Vec<Option<(u32, u32)>> = origins
        .said()
        .iter()
        .map(|said| origins.end_of(&said.place))
        .collect();
    assert_eq!(starts, [(1, 1), (2, 1), (3, 1), (5, 1), (6, 1), (8, 1)]);
    assert_eq!(
        ends,
        [
            Some((1, 20)),
            Some((2, 30)),
            Some((4, 20)),
            Some((5, 14)),
            Some((6, 3)),
            Some((8, 14)),
        ]
    );
    let words: Vec<Option<Words>> = origins
        .said()
        .iter()
        .map(|said| origins.words_of(&said.place))
        .collect();
    assert_eq!(
        words,
        [
            Some(((1, 1), (1, 20))),
            Some(((2, 1), (2, 30))),
            Some(((3, 4), (4, 20))),
            Some(((5, 4), (5, 14))),
            Some(((6, 3), (6, 3))),
            Some(((8, 1), (8, 14))),
        ]
    );
    let mut elsewhere = origins.said()[0].place.clone();
    elsewhere.col = 2;
    assert_eq!(origins.end_of(&elsewhere), None);
    assert_eq!(origins.words_of(&elsewhere), None);
    let renamed = origins.renamed("main.pap", "other.pap");
    let moved = &renamed.said()[0].place;
    assert_eq!(renamed.end_of(moved), Some((1, 20)));
}
