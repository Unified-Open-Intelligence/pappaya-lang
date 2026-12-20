mod fuzzing;
mod programs;
mod random;
mod root;

use std::env::{self, VarError};
use std::fs;
use std::num::{NonZeroU64, NonZeroUsize};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::str::FromStr;

use pappaya_check::{check, resolved};
use pappaya_cli::colour::Colour;
use pappaya_cli::report::painted_blocks;
use pappaya_diag::Diagnostic;
use pappaya_interp::{Halt, MemoryHost, Stopped, Value, run_main_limited};
use pappaya_syntax::ast::Program;
use pappaya_syntax::{format, parse, render, shape};
use random::Random;

const DEFAULT_CASES: NonZeroUsize =
    NonZeroUsize::new(fuzzing::DEFAULT_CASES).expect("non-zero cases");
const DEFAULT_SEED: NonZeroU64 = NonZeroU64::new(0x5eed_9a99_a7a0_0001).expect("non-zero seed");
const MAX_MUTATIONS: usize = 3;
const STEP_BUDGET: u64 = 100_000;
const MAX_CUT_CHARS: usize = 5;

const FRAGMENTS: &[&str] = &[
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    ",",
    ";",
    ".",
    "?",
    "=",
    "==",
    "-",
    "+",
    "*",
    "/",
    "%",
    "<",
    "not ",
    "and ",
    "or ",
    "inout ",
    "sink ",
    "let ",
    "var ",
    "return ",
    "match ",
    "if ",
    "_",
    "0",
    "-1",
    "9223372036854775807",
    "1e400",
    "0.5",
    "\"x\"",
    "\"\\",
    "é",
    "\t",
    "\r",
    "\u{7}",
    "\u{202e}",
    "日",
    "Some(",
    "Ok(",
    "Reply.",
];

#[derive(Clone, Copy)]
enum Mutation {
    Delete,
    Double,
    Insert,
}

const MUTATIONS: [Mutation; 3] = [Mutation::Delete, Mutation::Double, Mutation::Insert];

fn pick<'a, T>(random: &mut Random, items: &'a [T]) -> &'a T {
    &items[random.below(items.len())]
}

fn seed_programs() -> Vec<String> {
    programs::programs_in("conformance", "papx")
        .iter()
        .map(|path| fs::read_to_string(path).expect("test program"))
        .collect()
}

fn char_boundaries(text: &str) -> Vec<usize> {
    text.char_indices()
        .map(|(at, _)| at)
        .chain([text.len()])
        .collect()
}

fn mutate_once(text: &str, random: &mut Random) -> String {
    let bounds = char_boundaries(text);
    let start = *pick(random, &bounds);
    let cut_ends: Vec<usize> = bounds.into_iter().filter(|&at| at >= start).collect();
    let end = *pick(random, &cut_ends[..cut_ends.len().min(MAX_CUT_CHARS + 1)]);
    let (head, middle, tail) = (&text[..start], &text[start..end], &text[end..]);
    match pick(random, &MUTATIONS) {
        Mutation::Delete => format!("{head}{tail}"),
        Mutation::Double => format!("{head}{middle}{middle}{tail}"),
        Mutation::Insert => format!("{head}{}{middle}{tail}", pick(random, FRAGMENTS)),
    }
}

fn mutant(seeds: &[String], random: &mut Random) -> String {
    let mut text = pick(random, seeds).clone();
    for _ in 0..=random.below(MAX_MUTATIONS) {
        text = mutate_once(&text, random);
    }
    text
}

fn diagnostics_of(checked: &Result<resolved::Program, Vec<Diagnostic>>) -> &[Diagnostic] {
    match checked {
        Ok(_) => &[],
        Err(diagnostics) => diagnostics,
    }
}

fn sorted_codes(diagnostics: &[Diagnostic]) -> Vec<&'static str> {
    let mut codes: Vec<&str> = diagnostics.iter().map(|found| found.code.id()).collect();
    codes.sort_unstable();
    codes
}

type Shown<'s> = &'s mut dyn FnMut(String);

fn shown(source: &str, diagnostics: &[Diagnostic], show: Shown<'_>) {
    painted_blocks(Path::new("mutant.papx"), source, diagnostics, Colour::Plain).for_each(show);
}

fn format_problem(source: &str, program: &Program) -> Result<(), String> {
    let formatted = match format(source) {
        Ok(formatted) => formatted,
        Err(error) => return Err(format!("the formatter refused a parsed program: {error:?}")),
    };
    let Ok(reparsed) = parse(&formatted) else {
        return Err(format!("formatted text does not parse:\n{formatted}"));
    };
    if shape(&reparsed) != shape(program) {
        return Err(format!(
            "formatted text parses to a different tree:\n{formatted}"
        ));
    }
    match format(&formatted) {
        Ok(again) if again == formatted => Ok(()),
        _ => Err(format!("formatting is not stable:\n{formatted}")),
    }
}

fn render_problem(
    program: &Program,
    codes: &[&str],
    render: fn(&Program) -> String,
    show: Shown<'_>,
) -> Option<String> {
    let rendered = render(program);
    let reparsed = match parse(&rendered) {
        Ok(reparsed) => reparsed,
        Err(syntax_error) => {
            shown(&rendered, &[syntax_error], show);
            return Some(format!("rendered text does not parse:\n{rendered}"));
        }
    };
    if shape(&reparsed) != shape(program) {
        return Some(format!(
            "rendered text parses to a different tree:\n{rendered}"
        ));
    }
    let rendered_again = render(&reparsed);
    if rendered_again != rendered {
        return Some(format!(
            "render is not stable:\n{rendered}\n---\n{rendered_again}"
        ));
    }
    let checked_after_render = check(&reparsed);
    let diagnostics_after_render = diagnostics_of(&checked_after_render);
    shown(&rendered, diagnostics_after_render, show);
    let codes_after_render = sorted_codes(diagnostics_after_render);
    if codes_after_render != codes {
        return Some(format!(
            "checker disagrees after render: {codes:?} then {codes_after_render:?}\n{rendered}"
        ));
    }
    None
}

struct Examined {
    problem: Option<String>,
    formatted: bool,
    ran: Option<Result<Value, Stopped>>,
}

fn examined(source: &str) -> (Examined, Vec<String>) {
    let mut rendered_blocks = Vec::new();
    let found = examined_showing(source, &mut |block| rendered_blocks.push(block));
    (found, rendered_blocks)
}

fn examined_showing(source: &str, show: Shown<'_>) -> Examined {
    let program = match parse(source) {
        Ok(program) => program,
        Err(syntax_error) => {
            shown(source, &[syntax_error], show);
            return Examined {
                problem: None,
                formatted: false,
                ran: None,
            };
        }
    };
    let checked = check(&program);
    let diagnostics = diagnostics_of(&checked);
    shown(source, diagnostics, show);
    let formatting = format_problem(source, &program);
    let formatted = formatting.is_ok();
    let problem =
        render_problem(&program, &sorted_codes(diagnostics), render, show).or(formatting.err());
    let ran = match (&problem, &checked) {
        (None, Ok(resolved)) => Some(run_main_limited(
            resolved,
            &mut MemoryHost::default(),
            STEP_BUDGET,
        )),
        _ => None,
    };
    let problem = match &ran {
        Some(Err(Stopped::Halt(Halt::Abort(abort)))) => {
            shown(source, &[abort.to_diagnostic()], show);
            problem
        }
        Some(Err(Stopped::Halt(Halt::Malformed(refusal)))) => Some(format!(
            "the checker accepted a program the interpreter refused: {refusal}"
        )),
        _ => problem,
    };
    Examined {
        problem,
        formatted,
        ran,
    }
}

#[test]
fn every_diagnostic_the_fuzzer_meets_is_rendered_the_rendered_program_included() {
    let use_after_sink = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../conformance/r5-modes/use-after-sink.papx"),
    )
    .expect("a conformance program");
    let (found, blocks) = examined(&use_after_sink);
    assert_eq!((found.problem, blocks.len()), (None, 2));
    let (found, blocks) = examined("function");
    assert_eq!((found.problem, blocks.len()), (None, 1));
    let (found, blocks) = examined("function main() -> Int { return 1 / 0; }");
    assert_eq!((found.problem, blocks.len()), (None, 1));
}

#[test]
fn the_rendered_program_s_diagnostics_show_the_rendered_line() {
    let one_line = "function take(sink xs: List[Int]) -> Int { return len(xs); }\n\
                    function main() -> Int { var x = [1]; let n = take(sink x); return len(x); }";
    let rendered = render(&parse(one_line).expect("the program parses"));
    let (line, text) = rendered
        .lines()
        .enumerate()
        .find(|(_, text)| text.contains("return len(x)"))
        .expect("the rendered program returns len(x)");
    assert_ne!(line, 1, "{rendered}");
    let (found, blocks) = examined(one_line);
    assert_eq!((found.problem, blocks.len()), (None, 2));
    assert!(
        blocks[0].contains(&format!(
            "\n2 | {}\n",
            one_line.lines().nth(1).expect("line 2").trim_start()
        )),
        "{}",
        blocks[0]
    );
    assert!(
        blocks[1].contains(&format!("\n{} | {text}\n", line + 1)),
        "{}",
        blocks[1]
    );
}

fn unparsable(_: &Program) -> String {
    "function".to_string()
}

#[test]
fn a_rendered_program_that_does_not_parse_shows_its_syntax_error() {
    let program = parse("function main() -> Int { return 1; }").expect("the program parses");
    let mut rendered_blocks = Vec::new();
    let problem = render_problem(&program, &[], unparsable, &mut |block| {
        rendered_blocks.push(block)
    });
    assert!(problem.is_some_and(|problem| problem.starts_with("rendered text does not parse")),);
    assert_eq!(rendered_blocks.len(), 1);
    assert!(
        rendered_blocks[0].starts_with("mutant.papx:1:9: P0"),
        "{}",
        rendered_blocks[0]
    );
    assert!(
        rendered_blocks[0].contains("\n1 | function\n"),
        "{}",
        rendered_blocks[0]
    );
}

fn setting<T: FromStr>(name: &str, found: Result<String, VarError>, default: T) -> T {
    match found {
        Err(VarError::NotPresent) => default,
        Ok(text) => text
            .parse()
            .unwrap_or_else(|_| panic!("{name}={text} is not a valid value")),
        Err(other) => panic!("{name}: {other}"),
    }
}

fn from_environment<T: FromStr>(name: &str, default: T) -> T {
    setting(name, env::var(name), default)
}

fn campaign(
    sources: impl Iterator<Item = String>,
    mut each_run: impl FnMut(&str, bool, Option<Result<Value, Stopped>>),
) -> Vec<String> {
    let mut problems = Vec::new();
    for source in sources {
        match catch_unwind(AssertUnwindSafe(|| examined_showing(&source, &mut drop))) {
            Ok(Examined {
                problem,
                formatted,
                ran,
            }) => {
                if let Some(problem) = problem {
                    problems.push(format!("{problem}\n--- from source:\n{source}"));
                }
                each_run(&source, formatted, ran);
            }
            Err(_) => {
                problems.push(format!("panic on:\n{source}"));
                each_run(&source, false, None);
            }
        }
    }
    problems
}

#[test]
fn mutated_programs_never_panic_and_render_stably() {
    let seeds = seed_programs();
    assert!(!seeds.is_empty(), "no conformance programs to mutate");
    let seed = from_environment("PAPPAYA_FUZZ_SEED", DEFAULT_SEED);
    let cases = from_environment("PAPPAYA_FUZZ_CASES", DEFAULT_CASES);
    let mut random = Random::new(seed);
    let mut formatted = 0;
    let mut unlike_any_seed = 0;
    let problems = campaign(
        (0..cases.get()).map(|_| mutant(&seeds, &mut random)),
        |source, was_formatted, _| {
            formatted += usize::from(was_formatted);
            unlike_any_seed +=
                usize::from(was_formatted && !seeds.iter().any(|seed| seed == source));
        },
    );
    if seed == DEFAULT_SEED && cases == DEFAULT_CASES {
        assert_eq!(
            formatted,
            fuzzing::FORMATTED_AT_DEFAULT,
            "the default run formats a different number of mutants; update tests/fuzzing/mod.rs and the design doc"
        );
        assert_eq!(
            unlike_any_seed,
            fuzzing::FORMATTED_UNLIKE_ANY_SEED,
            "the default run formats a different number of new programs; update tests/fuzzing/mod.rs and the design doc"
        );
    }
    assert!(
        problems.is_empty(),
        "{} problems; first:\n{}",
        problems.len(),
        problems[0]
    );
}

#[test]
#[should_panic(expected = "PAPPAYA_FUZZ_CASES=0 is not a valid value")]
fn a_campaign_of_zero_cases_is_refused() {
    setting("PAPPAYA_FUZZ_CASES", Ok("0".to_string()), DEFAULT_CASES);
}

#[test]
fn a_string_that_looks_like_a_span_is_compared_not_dropped() {
    let tree = |text: &str| {
        shape(
            &parse(&format!(
                "function main() -> String {{ return \"{text}\"; }}"
            ))
            .expect("parses"),
        )
    };
    assert_ne!(tree("Span { a }"), tree("Span { b }"));
    assert_ne!(tree("\\\"Span { a }"), tree("\\\"Span { b }"));
    assert_eq!(tree("Span { a }"), tree("Span { a }"));
}

#[test]
fn the_campaign_runs_programs_with_loops_and_ends_those_that_never_stop() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let counting = fs::read_to_string(root.join("r8-statements/while-loop.papx"))
        .expect("the while-loop conformance program");
    let up_to = |turns: u64, extra: &str| {
        format!(
            "function main() -> Int {{ var n = 0; while n < {turns} {{ n = n + 1; }} {extra}return n; }}"
        )
    };
    let turns_for_the_whole_budget: u64 = (100_000 - 4) / 2;
    let programs = [
        counting,
        "function main() -> Int { var n = 0; while true { n = n + 1; } return n; }".to_string(),
        "function main() { var s = \"x\"; while true { s = s + s; } }".to_string(),
        "function main() -> Int { return missing; }".to_string(),
        up_to(turns_for_the_whole_budget, ""),
        up_to(turns_for_the_whole_budget, "let spare = 0; "),
    ];
    let mut runs = Vec::new();
    let problems = campaign(programs.into_iter(), |_, _, ran| runs.push(ran));
    assert!(problems.is_empty(), "{problems:?}");
    let whole_budget = i64::try_from(turns_for_the_whole_budget).expect("a small count");
    assert_eq!(
        runs,
        [
            Some(Ok(Value::Int(10))),
            Some(Err(Stopped::OutOfSteps)),
            Some(Err(Stopped::OutOfSteps)),
            None,
            Some(Ok(Value::Int(whole_budget))),
            Some(Err(Stopped::OutOfSteps)),
        ]
    );
}
