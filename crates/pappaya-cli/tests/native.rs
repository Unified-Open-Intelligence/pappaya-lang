mod command;
mod common;
mod english_cases;
mod example_runs;
#[cfg(unix)]
mod executable;
mod guide_examples;
mod root;
mod runtime_cache;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::Mutex;

use common::{Scratch, text};
use english_cases::{EnglishSource, STRICT_FILE};
use example_runs::EXAMPLE_RUNS;
use guide_examples::{ENGLISH_FILE, Example, PROGRAM_FILE, all_examples, examples, shows_no_run};
use pappaya_cli::conformance::{Expectation, parse_expectation, run_suite};
use pappaya_interp::Stream;
use pappaya_rust::build::{CACHE_VARIABLE, RUSTUP_HOME_VARIABLE};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use runtime_cache::one_runtime_and_its_lock;
#[cfg(unix)]
use runtime_cache::{open_gate_once_asked, recording_rustup_root, runtime_compiles};

const PAPPAYA: &str = env!("CARGO_BIN_EXE_pappaya");
const GUIDE: &str = "docs/guide";
const GRAMMAR_GAP_PROGRAMS: &str = "crates/pappaya-cli/tests/grammar-gap-programs";
const GRAMMAR_GAP_PROGRAM_COUNT: usize = 24;
const ENGLISH_CASES: &str = "spec/english-conformance";
const STRICT_FIRST_ENGLISH_CASES: usize = 92;
const EXIT_REJECTED: i32 = 3;

fn repo_root() -> PathBuf {
    std::path::absolute(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .expect("an absolute repository root")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Streams {
    Ordinary,
    Refusing(Stream),
    ReadOnly(Stream),
    WriteOnlyInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Check {
    Accepts,
    Rejects,
}

#[derive(Debug, Clone)]
struct Case {
    name: String,
    shown_as: String,
    fixtures: Option<PathBuf>,
    stdin: Vec<u8>,
    args: Vec<String>,
    streams: Streams,
    files: Vec<(String, String)>,
    check: Check,
    shown_command: Option<Vec<String>>,
    few_descriptors: bool,
    recorded: Option<Recorded>,
}

#[derive(Debug, Clone, Default)]
struct Recorded {
    status: i32,
    stdout: String,
    stderr: String,
    folder: Option<BTreeMap<String, String>>,
    afterwards: BTreeMap<String, String>,
}

impl Recorded {
    fn matches(&self, outcome: &Outcome) -> bool {
        let folder = self.folder.as_ref().map(|given| {
            given
                .iter()
                .chain(&self.afterwards)
                .map(|(name, text)| (PathBuf::from(name), text.clone().into_bytes()))
                .collect::<BTreeMap<_, _>>()
        });
        outcome.status.code() == Some(self.status)
            && outcome.stdout == self.stdout.as_bytes()
            && outcome.stderr == self.stderr.as_bytes()
            && folder.is_none_or(|folder| folder == outcome.files)
    }
}

impl Case {
    fn new(name: String, program: &Path) -> Case {
        Case {
            shown_as: program.display().to_string(),
            name,
            fixtures: None,
            stdin: Vec::new(),
            args: Vec::new(),
            streams: Streams::Ordinary,
            files: Vec::new(),
            check: Check::Accepts,
            shown_command: None,
            few_descriptors: false,
            recorded: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Outcome {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    files: BTreeMap<PathBuf, Vec<u8>>,
}

impl Outcome {
    fn described(&self) -> String {
        format!(
            "{}\nstdout {:?}\nstderr {:?}\nfiles {:?}",
            self.status,
            String::from_utf8_lossy(&self.stdout),
            String::from_utf8_lossy(&self.stderr),
            self.files.keys().collect::<Vec<_>>()
        )
    }
}

fn conformance_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    let suite = repo_root().join("conformance");
    let mut folders: Vec<PathBuf> = fs::read_dir(&suite)
        .expect("the conformance folder")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    for folder in folders {
        let mut programs: Vec<PathBuf> = fs::read_dir(&folder)
            .expect("a rule folder")
            .map(|entry| entry.expect("an entry").path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "papx"))
            .collect();
        programs.sort();
        for program in programs {
            let header = parse_expectation(
                &fs::read_to_string(program.with_extension("expect")).expect("an expectation"),
            )
            .expect("a valid expectation");
            if header.setup.unix_only && !cfg!(unix) {
                continue;
            }
            let name = program
                .strip_prefix(repo_root())
                .expect("inside the repository")
                .display()
                .to_string();
            let mut case = Case::new(name, &program);
            case.stdin = header.setup.stdin.into_bytes();
            case.args = header.setup.args;
            case.streams = header
                .setup
                .closed
                .map_or(Streams::Ordinary, Streams::Refusing);
            case.check = match header.expect {
                Expectation::Error(_) | Expectation::Fix(_) => Check::Rejects,
                Expectation::Abort(_) | Expectation::Value(_) | Expectation::Exit(_) => {
                    Check::Accepts
                }
            };
            cases.push(case);
        }
    }
    cases
}

fn grammar_gap_cases() -> Vec<Case> {
    let folder = repo_root().join(GRAMMAR_GAP_PROGRAMS);
    let mut programs: Vec<PathBuf> = fs::read_dir(&folder)
        .expect("the grammar gap programs")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "papx"))
        .collect();
    programs.sort();
    programs
        .iter()
        .map(|program| {
            let name = program
                .strip_prefix(repo_root())
                .expect("inside the repository")
                .display()
                .to_string();
            let mut case = Case::new(name, program);
            case.fixtures = Some(folder.clone());
            case
        })
        .collect()
}

fn strict_first_english_cases(scratch: &Scratch) -> Vec<Case> {
    english_cases::cases()
        .iter()
        .filter(|case| case.accepted() && case.english_source() == EnglishSource::Says)
        .map(|case| strict_first_english_case(scratch, case))
        .collect()
}

fn strict_first_english_case(scratch: &Scratch, english: &english_cases::Case) -> Case {
    let strict = english
        .strict_program()
        .expect("a case written in strict code first has its strict program");
    let folder = scratch.dir().join("english").join(&english.name);
    fs::create_dir_all(&folder).expect("a folder for the strict program");
    let program = folder.join(STRICT_FILE);
    fs::write(&program, &strict).expect("the strict program");
    let given = english.named("file:");
    let mut case = Case::new(format!("{ENGLISH_CASES}/{}.papx", english.name), &program);
    case.shown_as = STRICT_FILE.to_string();
    case.fixtures = Some(folder);
    case.args = english.tagged("argument:");
    case.stdin = english.input().into_bytes();
    case.files = given.clone();
    case.recorded = Some(Recorded {
        status: english.status(),
        stdout: english.stream_text("output:", "output"),
        stderr: english.strict_error(),
        folder: Some(
            std::iter::once((STRICT_FILE.to_string(), strict))
                .chain(given)
                .collect(),
        ),
        afterwards: english.named("written:").into_iter().collect(),
    });
    case
}

fn strict_first_english_programs() -> BTreeSet<String> {
    fs::read_dir(repo_root().join(ENGLISH_CASES))
        .expect("the English cases")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "papx"))
        .map(|path| {
            format!(
                "{ENGLISH_CASES}/{}",
                path.file_name().expect("a file name").to_string_lossy()
            )
        })
        .collect()
}

fn example_cases() -> Vec<Case> {
    let examples = repo_root().join("examples");
    EXAMPLE_RUNS
        .iter()
        .map(|example| {
            let mut case = Case::new(
                format!("examples/{} {}", example.program, example.args.join(" ")),
                &examples.join(example.program),
            );
            case.shown_as = example.program.to_string();
            case.fixtures = Some(examples.clone());
            case.args = example.args.iter().map(|arg| (*arg).to_string()).collect();
            case.stdin = example.stdin.map_or_else(Vec::new, |file| {
                fs::read(examples.join(file)).expect("example input")
            });
            case.recorded = Some(Recorded {
                status: example.status,
                stdout: example.stdout.to_string(),
                stderr: example.stderr.to_string(),
                folder: None,
                afterwards: BTreeMap::new(),
            });
            case
        })
        .collect()
}

const OPEN_TYPE_EDGES: [&str; 33] = [
    "a-binding-compared-with-a-list-of-itself",
    "a-binding-of-partly-open-type-pushed-into-a-typed-list",
    "a-chain-of-thirty-four-comparisons-pinned-at-its-end",
    "a-list-literal-of-two-empty-lists-settled-as-two-list-types",
    "a-match-on-err-with-arms-of-two-types",
    "a-match-on-err-with-only-a-some-arm",
    "a-payload-of-open-type-used-as-an-int",
    "a-some-arm-over-get-on-an-empty-list-settled-as-a-list-of-int",
    "a-widened-comparison-whose-right-side-changes-a-counter",
    "an-item-of-open-type-used-as-an-int",
    "bindings-of-partly-open-type-compared-passed-and-iterated",
    "bindings-that-learn-their-type-through-each-other",
    "empty-lists-of-open-type-passed-summed-and-listed",
    "errs-of-open-type-settled-as-two-result-types",
    "every-other-arm-returns-past-a-payload-of-open-type",
    "for-over-a-value-never-made",
    "for-over-an-empty-list-of-open-type",
    "four-nested-bindings-of-open-type",
    "index-into-a-value-never-made",
    "len-of-an-empty-list-of-open-type",
    "match-on-a-binding-of-open-type",
    "match-on-a-none-of-open-type",
    "match-on-a-value-never-made",
    "nones-of-open-type-settled-as-two-option-types",
    "one-empty-list-bound-as-two-list-types-the-other-way-round",
    "one-empty-list-bound-as-two-list-types",
    "open-lists-options-and-results-bound-at-two-types",
    "payloads-of-open-type-compared-with-record-fields",
    "results-of-get-on-bindings-of-open-type-compared",
    "two-bindings-of-partly-open-type-compared",
    "two-empty-lists-settled-as-two-list-types-compared-the-other-way-round",
    "two-empty-lists-settled-as-two-list-types-compared",
    "wrapped-values-of-open-type-compared",
];

const EDGES: [(&str, &str, Streams); 68] = [
    (
        "values-of-open-type-with-nowhere-to-go",
        "function main() -> Int {\n    [];\n    None;\n    [None];\n    [[], [1]];\n    [Some([])];\n    return 0;\n}\n",
        Streams::Ordinary,
    ),
    (
        "an-index-into-an-empty-list-whose-value-has-nowhere-to-go",
        "function main(out: Stdout) -> Int {\n    print(out, \"before\");\n    [][0] == 1;\n    [][0];\n    return 0;\n}\n",
        Streams::Ordinary,
    ),
    (
        "an-abort-after-wide-letters",
        "function main() -> Int {\n    let s = \"\u{65e5}\u{672c}\"; let z = 0; return 1 / z;\n}\n",
        Streams::Ordinary,
    ),
    (
        "an-abort-after-combining-marks-emoji-and-a-flag",
        "function main() -> Int {\n    let s = \"e\u{301}\u{1f469}\u{200d}\u{1f4bb}\u{1f1fa}\u{1f1f8}\u{231a}\u{fe0e}\"; let z = 0; return 1 / z;\n}\n",
        Streams::Ordinary,
    ),
    (
        "an-abort-after-tabs-and-a-wide-letter",
        "function main() -> Int {\n    let s = \"\u{65e5}\";\tlet z = 0;\treturn 1 / z;\n}\n",
        Streams::Ordinary,
    ),
    (
        "an-abort-after-a-format-character-and-a-line-separator",
        "function main() -> Int {\n    let s = \"a\u{200b}b\u{2028}c\"; let z = 0; return 1 / z;\n}\n",
        Streams::Ordinary,
    ),
    (
        "an-abort-whose-span-covers-wide-letters",
        "function main() -> Int {\n    let z = 0;\n    return len(\"\u{65e5}\u{672c}\u{8a9e}\") / z;\n}\n",
        Streams::Ordinary,
    ),
    (
        "an-abort-on-a-crlf-line-with-wide-letters",
        "function main() -> Int {\r\n    let s = \"\u{65e5}\u{672c}\"; let z = 0; return 1 / z;\r\n}\r\n",
        Streams::Ordinary,
    ),
    (
        "an-index-abort-on-a-line-with-wide-letters",
        "function main() -> Int {\n    let xs = [\"\u{65e5}\u{672c}\"]; return len(xs[3]);\n}\n",
        Streams::Ordinary,
    ),
    (
        "values-moved-at-their-last-use",
        "struct Pair { left: List[Int], right: List[Int] }\nenum L { Nil, Cons(Int, L) }\nfunction add(sink xs: List[Int], v: Int) -> List[Int] {\n    push(inout xs, v);\n    return xs;\n}\nfunction cons(i: Int, sink l: L) -> L {\n    return L.Cons(i, l);\n}\nfunction kept(xs: List[Int]) -> List[Int] {\n    return xs;\n}\nfunction twice(sink xs: List[Int]) -> Pair {\n    let first = xs;\n    return Pair { left: first, right: xs };\n}\nfunction both(sink xs: List[Int]) -> Pair {\n    return Pair { left: xs, right: xs };\n}\nfunction main(out: Stdout) {\n    var xs = [0];\n    var i = 0;\n    while i < 3 {\n        xs = add(sink xs, i);\n        i = i + 1;\n    }\n    var l = L.Nil;\n    for n in xs {\n        l = cons(n, sink l);\n    }\n    var ys = [1];\n    ys = add(sink ys, 2);\n    let p = twice(sink ys);\n    print(out, to_string(len(both(sink kept(xs)).left)));\n    match l {\n        L.Cons(head, rest) => { print(out, to_string(head)); }\n        L.Nil => {}\n    }\n}\n",
        Streams::Ordinary,
    ),
    (
        "inout-index-checked-before-a-later-index-runs",
        "function put(inout n: Int) {\n    n = 4;\n}\n\nfunction main() {\n    var g = [[0]];\n    put(inout g[1][1 / 0]);\n}\n",
        Streams::Ordinary,
    ),
    (
        "match-on-a-value-never-made",
        "enum Color { Red }\n\nfunction main() -> Result[Int, String] {\n    match Err(\"stop\")? {\n        Color.Red => {}\n    }\n    return Ok(0);\n}\n",
        Streams::Ordinary,
    ),
    (
        "for-over-a-value-never-made",
        "function main() -> Result[Int, String] {\n    for x in Err(\"stop\")? {}\n    return Ok(0);\n}\n",
        Streams::Ordinary,
    ),
    (
        "index-into-a-value-never-made",
        "function main() -> Result[Int, String] {\n    match (Err(\"stop\")?)[0] {\n        0 => {}\n        _ => {}\n    }\n    return Ok(1);\n}\n",
        Streams::Ordinary,
    ),
    (
        "for-over-an-empty-list-of-open-type",
        "function main() -> Result[Int, String] {\n    for x in Ok([])? {}\n    return Ok(7);\n}\n",
        Streams::Ordinary,
    ),
    (
        "match-on-a-none-of-open-type",
        "function main() -> Result[Int, String] {\n    match Ok(None)? {\n        _ => {}\n    }\n    return Ok(7);\n}\n",
        Streams::Ordinary,
    ),
    (
        "names-in-any-case",
        "struct Point_xy { xPos: Int }\nenum Light { RED_ON, Off }\n\nfunction doIt(aB: Point_xy) -> Int {\n    let myValue = aB.xPos;\n    return myValue;\n}\n\nfunction main() -> Int {\n    let l = Light.RED_ON;\n    return doIt(Point_xy { xPos: 3 });\n}\n",
        Streams::Ordinary,
    ),
    (
        "statement-after-return",
        "function main() -> Int {\n    let x = 1;\n    return 0;\n    x;\n}\n",
        Streams::Ordinary,
    ),
    (
        "covered-arm-after-wildcard",
        "function main() -> Int {\n    match true {\n        _ => { return 1; }\n        false => {}\n    }\n    return 2;\n}\n",
        Streams::Ordinary,
    ),
    (
        "double-negation",
        "function main() -> Float {\n    return -(-1.0);\n}\n",
        Streams::Ordinary,
    ),
    (
        "a-record-named-box",
        "struct Box {}\nenum Tree { Leaf, Branch(Tree) }\n\nfunction main() -> Tree {\n    let b = Box {};\n    return Tree.Branch(Tree.Leaf);\n}\n",
        Streams::Ordinary,
    ),
    (
        "while-true-left-by-return",
        "function main(input: Stdin) -> Int {\n    var count = 0;\n    while true {\n        match read_line(input) {\n            Ok(line) => {\n                match line {\n                    Some(text) => { count = count + 1; }\n                    None => { return count; }\n                }\n            }\n            Err(e) => { return -1; }\n        }\n    }\n    return count;\n}\n",
        Streams::Ordinary,
    ),
    (
        "print-to-read-only-stdout",
        "function main(out: Stdout) {\n    print(out, \"x\");\n}\n",
        Streams::ReadOnly(Stream::Stdout),
    ),
    (
        "result-to-read-only-stdout",
        "function main() -> Int {\n    return 7;\n}\n",
        Streams::ReadOnly(Stream::Stdout),
    ),
    (
        "print-to-read-only-stderr",
        "function main(err: Stderr) {\n    print(err, \"x\");\n}\n",
        Streams::ReadOnly(Stream::Stderr),
    ),
    (
        "abort-with-read-only-stderr",
        "function main(out: Stdout) -> Int {\n    print(out, \"before\");\n    return 1 / 0;\n}\n",
        Streams::ReadOnly(Stream::Stderr),
    ),
    (
        "error-to-read-only-stderr",
        "function main() -> Result[Int, String] {\n    return Err(\"no\");\n}\n",
        Streams::ReadOnly(Stream::Stderr),
    ),
    (
        "read-all-from-write-only-stdin",
        "function main(input: Stdin) -> Result[String, IoError] {\n    return read_all(input);\n}\n",
        Streams::WriteOnlyInput,
    ),
    (
        "read-line-from-write-only-stdin",
        "function main(input: Stdin) -> Result[Option[String], IoError] {\n    return read_line(input);\n}\n",
        Streams::WriteOnlyInput,
    ),
    (
        "len-of-an-empty-list-of-open-type",
        "function main() -> Result[Int, String] {\n    return Ok(len(Ok([])?));\n}\n",
        Streams::Ordinary,
    ),
    (
        "compare-a-value-never-made",
        "function main() -> Result[Bool, String] {\n    return Ok(Err(\"stop\")? == 2);\n}\n",
        Streams::Ordinary,
    ),
    (
        "match-on-a-binding-of-open-type",
        "function main(out: Stdout) -> Result[Int, String] {\n    for x in Ok([])? {\n        match x {\n            _ => {}\n        }\n    }\n    print(out, \"after\");\n    return Ok(3);\n}\n",
        Streams::Ordinary,
    ),
    (
        "record-literal-compared-in-a-condition",
        "struct P { n: Int }\n\nfunction same(p: P) -> Bool {\n    if ((P { n: 1 }) == p) == true {\n        return true;\n    }\n    return false;\n}\n\nfunction main() -> Bool {\n    return same(P { n: 1 });\n}\n",
        Streams::Ordinary,
    ),
    (
        "record-literals-in-every-head",
        "struct R { r: Result[Int, String], s: String }\n\nfunction main() -> Result[Int, String] {\n    if not ((R { r: Ok(1), s: \"a\" }).r? == 1) {\n        return Ok(0);\n    }\n    match (R { r: Ok(2), s: \"b\" }).s {\n        \"b\" => { return Ok((R { r: Ok(5), s: \"c\" }).r?); }\n        _ => {}\n    }\n    while (R { r: Ok(1), s: \"\" }).r? == 2 {}\n    return Ok(9);\n}\n",
        Streams::Ordinary,
    ),
    (
        "an-item-of-open-type-used-as-an-int",
        "function f() -> Result[Int, String] {\n    for z in Ok([])? {\n        return Ok(z);\n    }\n    return Ok(5);\n}\n\nfunction main() -> Result[Int, String] {\n    return f();\n}\n",
        Streams::Ordinary,
    ),
    (
        "a-payload-of-open-type-used-as-an-int",
        "function f() -> Result[Int, String] {\n    match get(Ok([])?, 0) {\n        Some(z) => { return Ok(z + 1); }\n        None => {}\n    }\n    return Ok(7);\n}\n\nfunction main() -> Result[Int, String] {\n    return f();\n}\n",
        Streams::Ordinary,
    ),
    (
        "every-other-arm-returns-past-a-payload-of-open-type",
        "function f() -> Result[Int, String] {\n    for z in Ok([])? {\n        let w = z + 1;\n    }\n    match get(Ok([])?, 0) {\n        Some(z) => { return Ok(z + 1); }\n        None => { return Ok(3); }\n    }\n}\n\nfunction main() -> Result[Int, String] {\n    return f();\n}\n",
        Streams::Ordinary,
    ),
    (
        "a-binding-of-partly-open-type-pushed-into-a-typed-list",
        "function f(k: Int) -> Result[Int, String] {\n    var acc: List[List[Int]] = [];\n    for z in Ok([[]])? {\n        push(inout acc, z);\n    }\n    match get(Ok([[]])?, 0) {\n        Some(y) => {\n            push(inout acc, y);\n        }\n        None => {\n        }\n    }\n    return Ok(len(acc));\n}\n\nfunction main() -> Result[Int, String] {\n    return f(1);\n}\n",
        Streams::Ordinary,
    ),
    (
        "bindings-of-partly-open-type-compared-passed-and-iterated",
        "function total(xs: List[Int]) -> Int {\n    var sum = 0;\n    for x in xs {\n        sum = sum + x;\n    }\n    return sum;\n}\n\nfunction f(out: Stdout) -> Result[Int, String] {\n    var seen: List[String] = [];\n    for z in Ok([[], [], []])? {\n        if z == [5] {\n            return Ok(99);\n        }\n        print(out, to_string(total(z)));\n    }\n    match get(Ok([[]])?, 0) {\n        Some(y) => {\n            push(inout seen, \"got \" + to_string(len(y)));\n            for w in y {\n                push(inout seen, w);\n            }\n        }\n        None => {\n        }\n    }\n    for s in seen {\n        print(out, s);\n    }\n    match get(Ok([])?, 3) {\n        Some(n) => {\n            return Ok(n * 2);\n        }\n        None => {\n            return Ok(len(seen));\n        }\n    }\n}\n\nfunction main(out: Stdout) -> Result[Int, String] {\n    return f(out);\n}\n",
        Streams::Ordinary,
    ),
    (
        "two-bindings-of-partly-open-type-compared",
        "function f() -> Result[Int, String] {\n    var acc: List[List[Int]] = [];\n    for a in Ok([[]])? {\n        for b in Ok([[]])? {\n            if a == b {\n                push(inout acc, b);\n            }\n        }\n    }\n    return Ok(len(acc));\n}\n\nfunction main() -> Result[Int, String] {\n    return f();\n}\n",
        Streams::Ordinary,
    ),
    (
        "bindings-that-learn-their-type-through-each-other",
        "function f(out: Stdout) -> Result[Int, String] {\n    var acc: List[List[Int]] = [];\n    for a in Ok([[]])? {\n        for b in Ok([[]])? {\n            if a == b {\n                push(inout acc, b);\n            }\n            for c in Ok([[], []])? {\n                if c != a {\n                    print(out, \"differ\");\n                }\n                if len(c) < len(b) {\n                    print(out, \"shorter\");\n                }\n            }\n        }\n    }\n    match get(Ok([])?, 0) {\n        Some(p) => {\n            match get(Ok([])?, 1) {\n                Some(q) => {\n                    if q == p {\n                        push(inout acc, [p]);\n                    }\n                }\n                None => {\n                }\n            }\n        }\n        None => {\n        }\n    }\n    return Ok(len(acc));\n}\n\nfunction main(out: Stdout) -> Result[Int, String] {\n    return f(out);\n}\n",
        Streams::Ordinary,
    ),
    (
        "a-binding-compared-with-a-list-of-itself",
        "function f(out: Stdout) -> Result[Int, String] {\n    var n = 0;\n    for z in Ok([[]])? {\n        if z == [z] {\n            n = n + 1;\n        }\n        if z != [z] {\n            n = n + 10;\n        }\n    }\n    for a in Ok([[]])? {\n        for b in Ok([[], []])? {\n            if a == [b] {\n                n = n + 100;\n            }\n            if b == [a] {\n                n = n + 1000;\n            }\n        }\n    }\n    return Ok(n);\n}\n\nfunction main(out: Stdout) -> Result[Int, String] {\n    return f(out);\n}\n",
        Streams::Ordinary,
    ),
    (
        "results-of-get-on-bindings-of-open-type-compared",
        "function f() -> Result[Int, String] {\n    var n = 0;\n    var acc: List[List[Int]] = [];\n    for a in Ok([[]])? {\n        for b in Ok([[]])? {\n            if get(a, 0) == get(b, 0) {\n                n = n + 1;\n            }\n            push(inout acc, b);\n        }\n    }\n    return Ok(n);\n}\n\nfunction main() -> Result[Int, String] {\n    return f();\n}\n",
        Streams::Ordinary,
    ),
    (
        "wrapped-values-of-open-type-compared",
        "function f(out: Stdout) -> Result[Int, String] {\n    var n = 0;\n    var acc: List[List[Int]] = [];\n    for a in Ok([[]])? {\n        for b in Ok([[]])? {\n            if get(a, 0) == get(b, 0) {\n                n = n + 1;\n            }\n            while get(a, 1) != get(b, 1) and n < 5 {\n                n = n + 1;\n            }\n            if Some(a) == Some(b) {\n                n = n + 10;\n            }\n            let o: Result[List[Int], String] = Ok(b);\n            if Ok(a) == o {\n                n = n + 100;\n            }\n            print(out, \"seen\");\n            push(inout acc, b);\n        }\n    }\n    return Ok(n + len(acc));\n}\n\nfunction main(out: Stdout) -> Result[Int, String] {\n    return f(out);\n}\n",
        Streams::Ordinary,
    ),
    (
        "payloads-of-open-type-compared-with-record-fields",
        "struct Box2 { xs: List[Int], o: Option[List[Int]] }\n\nfunction f() -> Result[Int, String] {\n    var n = 0;\n    let p = Box2 { xs: [], o: None };\n    for y in Ok([[[]]])? {\n        match get(y, 0) {\n            Some(a) => {\n                match get(y, 0) {\n                    Some(b) => {\n                        if b == p.xs {\n                            n = n + 1;\n                        }\n                        if a == b {\n                            n = n + 10;\n                        }\n                        if p.o == Some(a) {\n                            n = n + 100;\n                        }\n                        if Some(b) != p.o {\n                            n = n + 1000;\n                        }\n                    }\n                    None => {\n                    }\n                }\n            }\n            None => {\n            }\n        }\n    }\n    return Ok(n);\n}\n\nfunction main() -> Result[Int, String] {\n    return f();\n}\n",
        Streams::Ordinary,
    ),
    (
        "four-nested-bindings-of-open-type",
        "function f() -> Result[Int, String] {\n    for z0 in Ok([])? {\n        for z1 in z0 {\n            for z2 in z1 {\n                for z3 in z2 {\n                    return Ok(z3 + 1);\n                }\n            }\n        }\n    }\n    return Ok(4);\n}\n\nfunction main() -> Result[Int, String] {\n    return f();\n}\n",
        Streams::Ordinary,
    ),
    (
        "a-match-on-err-with-arms-of-two-types",
        "enum Color { Red }\n\nfunction main() -> Result[Int, String] {\n    match Err(\"stop\")? {\n        Some(x) => {}\n        Color.Red => {}\n    }\n    return Ok(7);\n}\n",
        Streams::Ordinary,
    ),
    (
        "a-match-on-err-with-only-a-some-arm",
        "function main() -> Result[Int, String] {\n    match Err(\"stop\")? {\n        Some(x) => {}\n    }\n    return Ok(7);\n}\n",
        Streams::Ordinary,
    ),
    (
        "one-empty-list-bound-as-two-list-types",
        "function main() -> Result[Int, String] {\n    for z in Ok([[]])? {\n        let a: List[Int] = z;\n        let b: List[String] = z;\n    }\n    return Ok(7);\n}\n",
        Streams::Ordinary,
    ),
    (
        "one-empty-list-bound-as-two-list-types-the-other-way-round",
        "function main() -> Result[Int, String] {\n    for z in Ok([[]])? {\n        let b: List[String] = z;\n        let a: List[Int] = z;\n    }\n    return Ok(7);\n}\n",
        Streams::Ordinary,
    ),
    (
        "open-lists-options-and-results-bound-at-two-types",
        "function count(xs: List[Int]) -> Int {\n    return len(xs);\n}\n\nfunction main(out: Stdout) -> Result[Int, String] {\n    var total = 0;\n    for z in Ok([[[]]])? {\n        let words: List[List[String]] = z;\n        for inner in z {\n            total = total + count(inner);\n        }\n        let numbers: List[List[Int]] = z;\n        print(out, to_string(len(words) + len(numbers)));\n    }\n    for o in Ok([None])? {\n        let a: Option[Int] = o;\n        let b: Option[String] = o;\n        if a == None and b == None {\n            print(out, \"both none\");\n        }\n    }\n    for r in Ok([Err(\"e\")])? {\n        let a: Result[Int, String] = r;\n        let b: Result[Bool, String] = r;\n        print(out, \"results\");\n    }\n    return Ok(total);\n}\n",
        Streams::Ordinary,
    ),
    (
        "a-widened-comparison-whose-right-side-changes-a-counter",
        "function next(inout counter: Int) -> Int {\n    counter = counter + 1;\n    return 0;\n}\n\nfunction main(out: Stdout) -> Result[Int, String] {\n    var counter = 0;\n    var n = 0;\n    var acc: List[List[Int]] = [];\n    for a in Ok([[]])? {\n        for b in Ok([[]])? {\n            if get(a, 0) == get(b, next(inout counter)) {\n                n = n + 1;\n            }\n            push(inout acc, b);\n        }\n    }\n    print(out, to_string(counter));\n    return Ok(n);\n}\n",
        Streams::Ordinary,
    ),
    (
        "two-empty-lists-settled-as-two-list-types-compared",
        "function main() -> Result[Bool, String] {\n    for a in Ok([[]])? {\n        for b in Ok([[]])? {\n            let numbers: List[Int] = a;\n            let words: List[String] = b;\n            return Ok(a == b);\n        }\n    }\n    return Ok(false);\n}\n",
        Streams::Ordinary,
    ),
    (
        "two-empty-lists-settled-as-two-list-types-compared-the-other-way-round",
        "function main() -> Result[Bool, String] {\n    for a in Ok([[]])? {\n        for b in Ok([[]])? {\n            let numbers: List[Int] = a;\n            let words: List[String] = b;\n            return Ok(b == a);\n        }\n    }\n    return Ok(false);\n}\n",
        Streams::Ordinary,
    ),
    (
        "a-some-arm-over-get-on-an-empty-list-settled-as-a-list-of-int",
        "function main() -> Result[Bool, String] {\n    for a in Ok([[]])? {\n        for b in Ok([[]])? {\n            let numbers: List[Int] = a;\n            let words: List[String] = b;\n            match get(a, 0) {\n                Some(x) => {}\n                None => {}\n            }\n            return Ok(true);\n        }\n    }\n    return Ok(false);\n}\n",
        Streams::Ordinary,
    ),
    (
        "a-list-literal-of-two-empty-lists-settled-as-two-list-types",
        "function main() -> Result[Bool, String] {\n    for a in Ok([[]])? {\n        for b in Ok([[]])? {\n            let numbers: List[Int] = a;\n            let words: List[String] = b;\n            return Ok(len(Ok([a, b])?) == 2);\n        }\n    }\n    return Ok(false);\n}\n",
        Streams::Ordinary,
    ),
    (
        "nones-of-open-type-settled-as-two-option-types",
        "function count(items: List[Option[Int]]) -> Int {\n    return len(items);\n}\n\nfunction main(out: Stdout) -> Result[Unit, String] {\n    for o in Ok([None])? {\n        for p in Ok([None])? {\n            let n: Option[Int] = o;\n            let s: Option[String] = p;\n            if o == p {\n                print(out, \"equal\");\n            }\n            if p != o {\n                print(out, \"differ\");\n            }\n            match o {\n                Some(x) => {\n                    print(out, \"some\");\n                }\n                None => {\n                    print(out, \"none\");\n                }\n            }\n            print(out, to_string(len(Ok([o, p])?)));\n            print(out, to_string(len([o, n])));\n            print(out, to_string(count([p, o])));\n        }\n    }\n    return Ok(());\n}\n",
        Streams::Ordinary,
    ),
    (
        "errs-of-open-type-settled-as-two-result-types",
        "function first(r: Result[Int, String]) -> String {\n    match r {\n        Ok(v) => {\n            return to_string(v);\n        }\n        Err(e) => {\n            return e;\n        }\n    }\n}\n\nfunction main(out: Stdout) -> Result[Unit, String] {\n    for r in Ok([Err(\"e\")])? {\n        for q in Ok([Err(\"f\")])? {\n            let a: Result[Int, String] = r;\n            let b: Result[Bool, String] = q;\n            if r == q {\n                print(out, \"equal\");\n            }\n            if q == r {\n                print(out, \"equal again\");\n            }\n            match r {\n                Ok(v) => {\n                    print(out, \"ok\");\n                }\n                Err(e) => {\n                    print(out, e);\n                }\n            }\n            print(out, to_string(len(Ok([r, q])?)));\n            print(out, first(q));\n            print(out, first(r));\n        }\n    }\n    return Ok(());\n}\n",
        Streams::Ordinary,
    ),
    (
        "empty-lists-of-open-type-passed-summed-and-listed",
        "function total(items: List[Int]) -> Int {\n    var sum = 0;\n    for item in items {\n        sum = sum + item;\n    }\n    return sum;\n}\n\nfunction main() -> Result[Int, String] {\n    for a in Ok([[]])? {\n        for b in Ok([[]])? {\n            let words: List[String] = b;\n            if b == a {\n                return Ok(total(a) + len(Ok([a, b])?) + len([b, [1]]) + len(Ok([[], a])?));\n            }\n        }\n    }\n    return Ok(0);\n}\n",
        Streams::Ordinary,
    ),
    (
        "ints-compared-with-their-limits-on-either-side",
        "function bump(inout calls: Int, n: Int) -> Int {\n    calls = calls + 1;\n    return n;\n}\n\nfunction say(out: Stdout, b: Bool) {\n    if b {\n        print(out, \"true\");\n    } else {\n        print(out, \"false\");\n    }\n}\n\nfunction main(out: Stdout) {\n    let n = 0;\n    var calls = 0;\n    let max = 9223372036854775807;\n    let min = -9223372036854775807 - 1;\n    say(out, n <= 9223372036854775807);\n    say(out, n > 9223372036854775807);\n    say(out, n >= -9223372036854775807 - 1);\n    say(out, n < -9223372036854775807 - 1);\n    say(out, n == -9223372036854775807 - 1);\n    say(out, n != -9223372036854775807 - 1);\n    say(out, n > -9223372036854775807 - 1);\n    say(out, -9223372036854775807 - 1 == n);\n    say(out, 9223372036854775807 >= n);\n    say(out, 9223372036854775807 < n);\n    say(out, n == 9223372036854775807);\n    say(out, n != 9223372036854775807);\n    say(out, bump(inout calls, n) <= 9223372036854775807);\n    say(out, 9223372036854775807 >= bump(inout calls, n));\n    say(out, -9223372036854775807 - 1 <= bump(inout calls, n));\n    print(out, to_string(calls));\n    print(out, to_string(max - 1 + 1));\n    print(out, to_string(min + 1 - 1));\n    print(out, to_string(max / -1));\n    print(out, to_string(min % -1));\n    print(out, to_string(max * 1));\n    say(out, 9223372036854775807 == 9223372036854775807);\n    print(out, to_string(-(-9223372036854775807)));\n}\n",
        Streams::Ordinary,
    ),
    (
        "types-that-hold-themselves-through-a-list-or-an-option",
        "struct Tree { n: Int, kids: List[Tree] }\nenum Node { Leaf(Int), Branch(List[Node]) }\nstruct Chain { n: Int, next: Option[Chain] }\n\nfunction main(out: Stdout) {\n    let tree = Tree { n: 1, kids: [Tree { n: 2, kids: [] }, Tree { n: 3, kids: [] }] };\n    let node = Node.Branch([Node.Leaf(4), Node.Branch([])]);\n    let chain = Chain { n: 5, next: Some(Chain { n: 6, next: None }) };\n    print(out, to_string(len(tree.kids)));\n    if tree == tree and node == node and chain == chain {\n        print(out, \"same\");\n    }\n}\n",
        Streams::Ordinary,
    ),
    (
        "heads-over-written-results-that-leave-early-or-go-on",
        "enum Color { Red }\n\nfunction matched(r: Result[Color, String]) -> Result[Int, String] {\n    match r? {\n        Color.Red => {}\n    }\n    return Ok(0);\n}\n\nfunction walked(r: Result[List[Int], String]) -> Result[Int, String] {\n    for x in r? {}\n    return Ok(1);\n}\n\nfunction indexed(r: Result[List[Int], String]) -> Result[Int, String] {\n    match (r?)[0] {\n        0 => {\n            return Ok(2);\n        }\n        _ => {\n            return Ok(3);\n        }\n    }\n}\n\nfunction maybe(r: Result[Option[Int], String]) -> Result[Int, String] {\n    match r? {\n        Some(x) => {\n            return Ok(x + 10);\n        }\n        None => {}\n    }\n    match r? {\n        _ => {\n            return Ok(7);\n        }\n    }\n}\n\nfunction say(out: Stdout, r: Result[Int, String]) {\n    match r {\n        Ok(n) => {\n            print(out, to_string(n));\n        }\n        Err(e) => {\n            print(out, e);\n        }\n    }\n}\n\nfunction main(out: Stdout) -> Result[Int, String] {\n    say(out, matched(Err(\"stop\")));\n    say(out, matched(Ok(Color.Red)));\n    say(out, walked(Err(\"stop\")));\n    say(out, walked(Ok([4, 5])));\n    say(out, indexed(Err(\"stop\")));\n    say(out, indexed(Ok([0])));\n    say(out, indexed(Ok([5])));\n    say(out, maybe(Err(\"stop\")));\n    say(out, maybe(Ok(None)));\n    say(out, maybe(Ok(Some(4))));\n    let never: Result[List[Int], String] = Err(\"stop\");\n    for x in never? {}\n    return Ok(9);\n}\n",
        Streams::Ordinary,
    ),
    (
        "for-loops-over-written-lists-taken-out-of-ok",
        "function first(xs: List[Int]) -> Result[Int, String] {\n    for z in Ok(xs)? {\n        return Ok(z);\n    }\n    return Ok(5);\n}\n\nfunction deepest(xs: List[List[List[List[Int]]]]) -> Result[Int, String] {\n    for z0 in Ok(xs)? {\n        for z1 in z0 {\n            for z2 in z1 {\n                for z3 in z2 {\n                    return Ok(z3 + 1);\n                }\n            }\n        }\n    }\n    return Ok(4);\n}\n\nfunction main(out: Stdout) -> Result[Int, String] {\n    let none: List[Int] = [];\n    for x in Ok(none)? {}\n    for x in Ok([1, 2])? {\n        match x {\n            _ => {\n                print(out, to_string(x));\n            }\n        }\n    }\n    print(out, to_string(first(none)?));\n    print(out, to_string(first([3])?));\n    print(out, to_string(deepest([[[[]]]])?));\n    print(out, to_string(deepest([[[[6]]]])?));\n    print(out, \"after\");\n    return Ok(len(Ok(none)?) + len(Ok([7])?));\n}\n",
        Streams::Ordinary,
    ),
    (
        "get-on-written-lists-matched-with-its-payload-used",
        "function plus_one(xs: List[Int]) -> Result[Int, String] {\n    match get(Ok(xs)?, 0) {\n        Some(z) => {\n            return Ok(z + 1);\n        }\n        None => {}\n    }\n    return Ok(7);\n}\n\nfunction every_arm_returns(xs: List[Int]) -> Result[Int, String] {\n    for z in Ok(xs)? {\n        let w = z + 1;\n    }\n    match get(Ok(xs)?, 0) {\n        Some(z) => {\n            return Ok(z + 1);\n        }\n        None => {\n            return Ok(3);\n        }\n    }\n}\n\nfunction main(out: Stdout) -> Result[Int, String] {\n    let none: List[Int] = [];\n    print(out, to_string(plus_one(none)?));\n    print(out, to_string(plus_one([4])?));\n    print(out, to_string(every_arm_returns(none)?));\n    return every_arm_returns([5, 6]);\n}\n",
        Streams::Ordinary,
    ),
    (
        "bindings-of-a-written-list-type-compared-either-way-round",
        "struct Box2 { xs: List[Int], o: Option[List[Int]] }\n\nfunction next(inout counter: Int) -> Int {\n    counter = counter + 1;\n    return 0;\n}\n\nfunction same(left: List[List[Int]], right: List[List[Int]]) -> Result[Bool, String] {\n    for a in Ok(left)? {\n        for b in Ok(right)? {\n            let numbers: List[Int] = a;\n            let more: List[Int] = b;\n            return Ok(a == b);\n        }\n    }\n    return Ok(false);\n}\n\nfunction same_the_other_way_round(left: List[List[Int]], right: List[List[Int]]) -> Result[Bool, String] {\n    for a in Ok(left)? {\n        for b in Ok(right)? {\n            let numbers: List[Int] = a;\n            let more: List[Int] = b;\n            return Ok(b == a);\n        }\n    }\n    return Ok(false);\n}\n\nfunction main(out: Stdout) -> Result[Int, String] {\n    let empty: List[Int] = [];\n    let lists: List[List[Int]] = [empty, [1], empty];\n    let nested: List[List[List[Int]]] = [[empty], [[1]]];\n    var n = 0;\n    var counter = 0;\n    var acc: List[List[Int]] = [];\n    for a in Ok(lists)? {\n        for b in Ok(lists)? {\n            if a == b {\n                push(inout acc, b);\n            }\n            for c in Ok(lists)? {\n                if c != a {\n                    n = n + 1;\n                }\n                if len(c) < len(b) {\n                    n = n + 1;\n                }\n            }\n            if get(a, 0) == get(b, 0) {\n                n = n + 10;\n            }\n            if get(a, 0) == get(b, next(inout counter)) {\n                n = n + 100;\n            }\n            while get(a, 1) != get(b, 1) and n < 5 {\n                n = n + 1;\n            }\n            if Some(a) == Some(b) {\n                n = n + 1000;\n            }\n            let o: Result[List[Int], String] = Ok(b);\n            if Ok(a) == o {\n                n = n + 10000;\n            }\n        }\n    }\n    for x in Ok(nested)? {\n        for b in Ok(lists)? {\n            if x == [b] {\n                n = n + 100000;\n            }\n            if [b] != x {\n                n = n + 1;\n            }\n        }\n    }\n    match get(Ok(lists)?, 1) {\n        Some(p) => {\n            match get(Ok(lists)?, 1) {\n                Some(q) => {\n                    if q == p {\n                        push(inout acc, p);\n                    }\n                }\n                None => {}\n            }\n        }\n        None => {}\n    }\n    let held = Box2 { xs: [], o: None };\n    for y in Ok(nested)? {\n        match get(y, 0) {\n            Some(a) => {\n                match get(y, 0) {\n                    Some(b) => {\n                        if b == held.xs {\n                            n = n + 1;\n                        }\n                        if a == b {\n                            n = n + 10;\n                        }\n                        if held.o == Some(a) {\n                            n = n + 100;\n                        }\n                        if Some(b) != held.o {\n                            n = n + 1000;\n                        }\n                    }\n                    None => {}\n                }\n            }\n            None => {}\n        }\n    }\n    print(out, to_string(counter));\n    print(out, to_string(len(acc)));\n    match same(lists, [[1]])? {\n        true => {\n            print(out, \"same\");\n        }\n        false => {\n            print(out, \"differ\");\n        }\n    }\n    match same_the_other_way_round(lists, lists)? {\n        true => {\n            print(out, \"same\");\n        }\n        false => {\n            print(out, \"differ\");\n        }\n    }\n    return Ok(n);\n}\n",
        Streams::Ordinary,
    ),
    (
        "bindings-of-a-written-list-type-bound-pushed-passed-and-listed",
        "function total(xs: List[Int]) -> Int {\n    var sum = 0;\n    for x in xs {\n        sum = sum + x;\n    }\n    return sum;\n}\n\nfunction pushed(lists: List[List[Int]]) -> Result[Int, String] {\n    var acc: List[List[Int]] = [];\n    for z in Ok(lists)? {\n        push(inout acc, z);\n    }\n    match get(Ok(lists)?, 0) {\n        Some(y) => {\n            push(inout acc, y);\n        }\n        None => {}\n    }\n    return Ok(len(acc));\n}\n\nfunction listed(lists: List[List[Int]]) -> Result[Int, String] {\n    for a in Ok(lists)? {\n        for b in Ok(lists)? {\n            let numbers: List[Int] = a;\n            let more: List[Int] = b;\n            match get(a, 0) {\n                Some(x) => {}\n                None => {}\n            }\n            if b == a {\n                return Ok(total(a) + len(Ok([a, b])?) + len([b, [1]]) + len(Ok([[], a])?));\n            }\n        }\n    }\n    return Ok(0);\n}\n\nfunction main(out: Stdout) -> Result[Int, String] {\n    let empty: List[Int] = [];\n    let lists: List[List[Int]] = [empty, [5], [1, 2]];\n    let words: List[List[String]] = [[\"a\", \"b\"]];\n    var seen: List[String] = [];\n    for z in Ok(lists)? {\n        let a: List[Int] = z;\n        let b: List[Int] = z;\n        if z == [5] {\n            print(out, \"five\");\n        }\n        print(out, to_string(total(z) + len(a) + len(b)));\n    }\n    match get(Ok(words)?, 0) {\n        Some(y) => {\n            push(inout seen, \"got \" + to_string(len(y)));\n            for w in y {\n                push(inout seen, w);\n            }\n        }\n        None => {}\n    }\n    for s in seen {\n        print(out, s);\n    }\n    print(out, to_string(pushed(lists)?));\n    print(out, to_string(pushed([])?));\n    print(out, to_string(listed(lists)?));\n    match get(Ok(empty)?, 3) {\n        Some(n) => {\n            return Ok(n * 2);\n        }\n        None => {\n            return Ok(len(seen));\n        }\n    }\n}\n",
        Streams::Ordinary,
    ),
    (
        "options-and-results-of-written-types-bound-compared-matched-and-listed",
        "function count(items: List[Option[Int]]) -> Int {\n    return len(items);\n}\n\nfunction first(r: Result[Int, String]) -> String {\n    match r {\n        Ok(v) => {\n            return to_string(v);\n        }\n        Err(e) => {\n            return e;\n        }\n    }\n}\n\nfunction main(out: Stdout) -> Result[Unit, String] {\n    let options: List[Option[Int]] = [None, Some(2)];\n    let results: List[Result[Int, String]] = [Err(\"e\"), Ok(3)];\n    for o in Ok(options)? {\n        for p in Ok(options)? {\n            let n: Option[Int] = o;\n            let s: Option[Int] = p;\n            if o == p {\n                print(out, \"equal\");\n            }\n            if p != o {\n                print(out, \"differ\");\n            }\n            match o {\n                Some(x) => {\n                    print(out, \"some \" + to_string(x));\n                }\n                None => {\n                    print(out, \"none\");\n                }\n            }\n            print(out, to_string(len(Ok([o, p])?)));\n            print(out, to_string(len([o, n])));\n            print(out, to_string(count([p, o])));\n        }\n    }\n    for r in Ok(results)? {\n        for q in Ok(results)? {\n            let a: Result[Int, String] = r;\n            let b: Result[Int, String] = q;\n            if r == q {\n                print(out, \"equal\");\n            }\n            if q == r {\n                print(out, \"equal again\");\n            }\n            match r {\n                Ok(v) => {\n                    print(out, \"ok\");\n                }\n                Err(e) => {\n                    print(out, e);\n                }\n            }\n            print(out, to_string(len(Ok([r, q])?)));\n            print(out, first(q));\n            print(out, first(r));\n        }\n    }\n    let nested: List[List[List[Int]]] = [[[]], [[4]]];\n    var total = 0;\n    for z in Ok(nested)? {\n        let numbers: List[List[Int]] = z;\n        for inner in z {\n            total = total + len(inner);\n        }\n        let more: List[List[Int]] = z;\n        print(out, to_string(len(numbers) + len(more)));\n    }\n    for o in Ok(options)? {\n        let a: Option[Int] = o;\n        let b: Option[Int] = o;\n        if a == None and b == None {\n            print(out, \"both none\");\n        }\n    }\n    print(out, to_string(total));\n    return Ok(());\n}\n",
        Streams::Ordinary,
    ),
    (
        "a-chain-of-thirty-four-comparisons-of-written-lists",
        "function f() -> Result[Int, String] {\n    let start: List[List[Int]] = [[]];\n    var acc: List[List[Int]] = [];\n    var n = 0;\n    for b0 in Ok(start)? { for b1 in Ok(start)? { for b2 in Ok(start)? { for b3 in Ok(start)? { for b4 in Ok(start)? { for b5 in Ok(start)? { for b6 in Ok(start)? { for b7 in Ok(start)? { for b8 in Ok(start)? { for b9 in Ok(start)? { for b10 in Ok(start)? { for b11 in Ok(start)? { for b12 in Ok(start)? { for b13 in Ok(start)? { for b14 in Ok(start)? { for b15 in Ok(start)? { for b16 in Ok(start)? { for b17 in Ok(start)? { for b18 in Ok(start)? { for b19 in Ok(start)? { for b20 in Ok(start)? { for b21 in Ok(start)? { for b22 in Ok(start)? { for b23 in Ok(start)? { for b24 in Ok(start)? { for b25 in Ok(start)? { for b26 in Ok(start)? { for b27 in Ok(start)? { for b28 in Ok(start)? { for b29 in Ok(start)? { for b30 in Ok(start)? { for b31 in Ok(start)? { for b32 in Ok(start)? { for b33 in Ok(start)? { for b34 in Ok(start)? {\n        if b0 == b1 { n = n + 1; }\n        if b1 == b2 { n = n + 1; }\n        if b2 == b3 { n = n + 1; }\n        if b3 == b4 { n = n + 1; }\n        if b4 == b5 { n = n + 1; }\n        if b5 == b6 { n = n + 1; }\n        if b6 == b7 { n = n + 1; }\n        if b7 == b8 { n = n + 1; }\n        if b8 == b9 { n = n + 1; }\n        if b9 == b10 { n = n + 1; }\n        if b10 == b11 { n = n + 1; }\n        if b11 == b12 { n = n + 1; }\n        if b12 == b13 { n = n + 1; }\n        if b13 == b14 { n = n + 1; }\n        if b14 == b15 { n = n + 1; }\n        if b15 == b16 { n = n + 1; }\n        if b16 == b17 { n = n + 1; }\n        if b17 == b18 { n = n + 1; }\n        if b18 == b19 { n = n + 1; }\n        if b19 == b20 { n = n + 1; }\n        if b20 == b21 { n = n + 1; }\n        if b21 == b22 { n = n + 1; }\n        if b22 == b23 { n = n + 1; }\n        if b23 == b24 { n = n + 1; }\n        if b24 == b25 { n = n + 1; }\n        if b25 == b26 { n = n + 1; }\n        if b26 == b27 { n = n + 1; }\n        if b27 == b28 { n = n + 1; }\n        if b28 == b29 { n = n + 1; }\n        if b29 == b30 { n = n + 1; }\n        if b30 == b31 { n = n + 1; }\n        if b31 == b32 { n = n + 1; }\n        if b32 == b33 { n = n + 1; }\n        if b33 == b34 { n = n + 1; }\n        push(inout acc, b34);\n    } } } } } } } } } } } } } } } } } } } } } } } } } } } } } } } } } } }\n    return Ok(n + len(acc));\n}\n\nfunction main() -> Result[Int, String] {\n    return f();\n}\n",
        Streams::Ordinary,
    ),
];

const FEW_DESCRIPTORS: [(&str, &str, Streams); 4] = [
    (
        "print-and-value-with-four-descriptors",
        "function main(out: Stdout) -> Int {\n    print(out, \"first\");\n    return 7;\n}\n",
        Streams::Ordinary,
    ),
    (
        "result-to-read-only-stdout-with-four-descriptors",
        "function main() -> Int {\n    return 7;\n}\n",
        Streams::ReadOnly(Stream::Stdout),
    ),
    (
        "write-to-read-only-stderr-with-four-descriptors",
        "function main(err: Stderr) {\n    write(err, \"x\");\n}\n",
        Streams::ReadOnly(Stream::Stderr),
    ),
    (
        "read-line-with-four-descriptors",
        "function main(input: Stdin) -> Result[Option[String], IoError] {\n    return read_line(input);\n}\n",
        Streams::Ordinary,
    ),
];

const CHAIN_LINKS: usize = 34;

fn comparison_chain(links: usize) -> String {
    let pad = |depth: usize| "    ".repeat(depth);
    let inside = pad(links + 2);
    let mut lines = vec![
        format!("{}var acc: List[List[Int]] = [];", pad(1)),
        format!("{}var n = 0;", pad(1)),
    ];
    lines.extend((0..=links).map(|link| format!("{}for b{link} in Ok([[]])? {{", pad(link + 1))));
    for link in 0..links {
        lines.push(format!("{inside}if b{link} == b{} {{", link + 1));
        lines.push(format!("{inside}    n = n + 1;"));
        lines.push(format!("{inside}}}"));
    }
    lines.push(format!("{inside}push(inout acc, b{links});"));
    lines.extend((0..=links).rev().map(|link| format!("{}}}", pad(link + 1))));
    lines.push(format!("{}return Ok(n + len(acc));", pad(1)));
    format!(
        "function f() -> Result[Int, String] {{\n{}\n}}\n\nfunction main() -> Result[Int, String] {{\n    return f();\n}}\n",
        lines.join("\n")
    )
}

#[derive(Clone, Copy)]
enum Link {
    Record,
    Option,
    Result,
    List,
    Choice,
    Nested,
}

impl Link {
    fn declared(self, link: usize) -> String {
        let next = link + 1;
        match self {
            Link::Record => format!("struct T{link} {{ x: T{next} }}"),
            Link::Option => format!("struct T{link} {{ x: Option[T{next}] }}"),
            Link::Result => format!("struct T{link} {{ x: Result[T{next}, Int] }}"),
            Link::List => format!("struct T{link} {{ x: List[T{next}] }}"),
            Link::Choice => format!("enum T{link} {{ Next(T{next}), Stop }}"),
            Link::Nested => {
                format!("struct T{link} {{ x: Option[Result[List[T{next}], Int]] }}")
            }
        }
    }

    fn head(self) -> Option<&'static str> {
        match self {
            Link::Record => None,
            Link::Option | Link::Nested => Some("T0 { x: None }"),
            Link::Result => Some("T0 { x: Err(7) }"),
            Link::List => Some("T0 { x: [] }"),
            Link::Choice => Some("T0.Stop"),
        }
    }
}

fn type_chain(kinds: &[Link], links: usize) -> String {
    let kind = |link: usize| kinds[link % kinds.len()];
    let mut lines: Vec<String> = (0..links).map(|link| kind(link).declared(link)).collect();
    lines.push(format!("struct T{links} {{ n: Int }}"));
    lines.push(String::new());
    lines.push("function same(a: T0) -> Bool {\n    return a == a;\n}\n".to_string());
    lines.push("function main(out: Stdout) {".to_string());
    if let Some(head) = kind(0).head() {
        lines.push(format!(
            "    let head = {head};\n    if same(head) {{\n        print(out, \"head\");\n    }}"
        ));
    }
    let last = links - 1;
    if let Link::Record = kind(last) {
        lines.push(format!(
            "    let tail = T{last} {{ x: T{links} {{ n: 6 }} }};\n    print(out, to_string(tail.x.n));\n    if tail == tail {{\n        print(out, \"tail\");\n    }}"
        ));
    }
    lines.push("    print(out, \"built\");\n}".to_string());
    lines.join("\n") + "\n"
}

fn inferred_chain(links: usize) -> String {
    let lets: Vec<String> = (0..links)
        .map(|link| format!("    let v{} = Some(v{link});", link + 1))
        .collect();
    format!(
        "function main(out: Stdout) {{\n    let v0 = 1;\n{}\n    if v{links} == v{links} {{\n        print(out, \"same\");\n    }}\n}}\n",
        lets.join("\n")
    )
}

fn deep_field(wrappers: usize) -> String {
    format!(
        "struct T0 {{ x: {}T1{} }}\nstruct T1 {{ n: Int }}\n\nfunction main(out: Stdout) {{\n    let head = T0 {{ x: None }};\n    if head == head {{\n        print(out, \"deep\");\n    }}\n}}\n",
        "Option[".repeat(wrappers),
        "]".repeat(wrappers)
    )
}

const DEEP_LIST: &str = "bench/programs/deep-list-200.papx";
const MIXED_CHAIN: &str = "bench/programs/mixed-chain-1000.papx";

fn deep_list() -> String {
    type_chain(&[Link::List], 200)
}

fn mixed_chain() -> String {
    type_chain(
        &[
            Link::Option,
            Link::Result,
            Link::List,
            Link::Choice,
            Link::Record,
            Link::Nested,
        ],
        1_000,
    )
}

fn generated_programs() -> Vec<(String, String)> {
    let families = [
        ("records", Link::Record),
        ("options", Link::Option),
        ("results", Link::Result),
        ("choices", Link::Choice),
        ("options-of-results-of-lists", Link::Nested),
    ];
    let mut programs = vec![(
        "a-chain-of-thirty-four-comparisons-pinned-at-its-end".to_string(),
        comparison_chain(CHAIN_LINKS),
    )];
    programs.extend(families.into_iter().map(|(name, kind)| {
        (
            format!("a-chain-of-150-{name}-each-holding-the-next"),
            type_chain(&[kind], 150),
        )
    }));
    programs.push((
        "a-chain-of-200-lists-each-holding-the-next".to_string(),
        deep_list(),
    ));
    programs.push((
        "a-chain-of-1000-types-mixing-every-way-of-holding-the-next".to_string(),
        mixed_chain(),
    ));
    programs.push((
        "an-option-inferred-200-deep-with-no-type-written".to_string(),
        inferred_chain(200),
    ));
    programs.push(("a-field-wrapped-in-90-options".to_string(), deep_field(90)));
    programs
}

#[test]
fn the_checked_in_chains_are_what_their_generators_write_byte_for_byte() {
    for (path, generated) in [(DEEP_LIST, deep_list()), (MIXED_CHAIN, mixed_chain())] {
        let stored = fs::read(repo_root().join(path))
            .unwrap_or_else(|error| panic!("cannot read {path}: {error}"));
        assert!(
            stored == generated.as_bytes(),
            "{path} is not what its generator writes"
        );
    }
}

fn edge_cases(scratch: &Scratch) -> Vec<Case> {
    let programs = generated_programs();
    let generated: Vec<(&str, &str, Streams)> = programs
        .iter()
        .map(|(name, program)| (name.as_str(), program.as_str(), Streams::Ordinary))
        .collect();
    let few = FEW_DESCRIPTORS.iter().filter(|_| cfg!(unix));
    for name in OPEN_TYPE_EDGES {
        assert!(
            EDGES
                .iter()
                .chain(&generated)
                .any(|(edge, _, _)| *edge == name),
            "`{name}` in OPEN_TYPE_EDGES names no edge"
        );
    }
    EDGES
        .iter()
        .chain(&generated)
        .map(|edge| (edge, false))
        .chain(few.map(|edge| (edge, true)))
        .map(|((name, program, streams), few_descriptors)| {
            let program_path = scratch.file(&format!("{name}.papx"), program);
            let mut case = Case::new(format!("edge {name}"), &program_path);
            case.streams = *streams;
            case.few_descriptors = few_descriptors;
            case.stdin = b"a line\n".to_vec();
            if OPEN_TYPE_EDGES.contains(name) {
                case.check = Check::Rejects;
            }
            case
        })
        .collect()
}

const TESTS_README: &str = "crates/pappaya-cli/tests/README.md";
const DISPOSITIONS: &str = "\n## Open-type edges\n";
const DISPOSITION_COLUMNS: [&str; 8] = [
    "Edge",
    "Disposition",
    "Code",
    "Refused at",
    "Path it covered",
    "Lowering still exercised",
    "Written-type counterpart",
    "Code pinned by",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Disposition {
    Refused,
    Builds,
}

#[derive(Debug, Default)]
struct Cell {
    text: String,
    code: Vec<String>,
}

#[derive(Debug)]
struct Row {
    edge: String,
    disposition: Disposition,
    code: Vec<String>,
    places: Vec<String>,
    covered: String,
    still: Cell,
    counterparts: Vec<String>,
    pinned_by: Vec<String>,
}

type Report = (String, String, u64, u64);

fn open_cell(rows: &mut [Vec<Cell>], in_cell: bool) -> Result<&mut Cell, String> {
    rows.last_mut()
        .and_then(|row| row.last_mut())
        .filter(|_| in_cell)
        .ok_or_else(|| "table text arrived outside any cell".to_string())
}

fn table_cells(section: &str) -> Result<Vec<Vec<Cell>>, String> {
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    let mut tables = 0;
    let mut in_table = false;
    let mut in_cell = false;
    for event in Parser::new_ext(section, Options::ENABLE_TABLES) {
        match event {
            Event::Start(Tag::Table(_)) => {
                tables += 1;
                in_table = true;
            }
            Event::End(TagEnd::Table) => in_table = false,
            Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(Vec::new()),
            Event::Start(Tag::TableCell) => {
                in_cell = true;
                rows.last_mut()
                    .ok_or("a table cell arrived outside any row")?
                    .push(Cell::default());
            }
            Event::End(TagEnd::TableCell) => in_cell = false,
            Event::Text(words) if in_table => open_cell(&mut rows, in_cell)?.text.push_str(&words),
            Event::Code(code) if in_table => {
                let cell = open_cell(&mut rows, in_cell)?;
                cell.text.push_str(&format!("`{code}`"));
                cell.code.push(code.to_string());
            }
            _ => {}
        }
    }
    match tables {
        1 => Ok(rows),
        found => Err(format!("the section holds {found} tables, not one")),
    }
}

fn disposition_row(cells: Vec<Cell>) -> Result<Row, String> {
    let [
        edge,
        disposition,
        code,
        places,
        covered,
        still,
        counterparts,
        pinned_by,
    ] = <[Cell; 8]>::try_from(cells)
        .map_err(|cells| format!("a row of {} cells, not 8", cells.len()))?;
    let edge = match edge.code.as_slice() {
        [name] if edge.text == format!("`{name}`") => name.clone(),
        _ => return Err(format!("`{}` is not one edge name", edge.text)),
    };
    let disposition = match disposition.text.trim() {
        "refused" => Disposition::Refused,
        "builds" => Disposition::Builds,
        other => return Err(format!("`{edge}` is `{other}`, not `refused` or `builds`")),
    };
    Ok(Row {
        edge,
        disposition,
        code: code.code,
        places: places.code,
        covered: covered.text.trim().to_string(),
        still,
        counterparts: counterparts.code,
        pinned_by: pinned_by.code,
    })
}

fn dispositions() -> Result<Vec<Row>, String> {
    let readme = fs::read_to_string(repo_root().join(TESTS_README))
        .map_err(|error| format!("cannot read {TESTS_README}: {error}"))?;
    let (_, after) = readme
        .split_once(DISPOSITIONS)
        .ok_or_else(|| format!("{TESTS_README} has no section `{}`", DISPOSITIONS.trim()))?;
    let mut rows = table_cells(after)?.into_iter();
    let header: Vec<String> = rows
        .next()
        .ok_or("the section's table is empty")?
        .into_iter()
        .map(|cell| cell.text)
        .collect();
    if header != DISPOSITION_COLUMNS {
        return Err(format!(
            "the table's columns are {header:?}, not {DISPOSITION_COLUMNS:?}"
        ));
    }
    rows.map(disposition_row).collect()
}

fn edge_programs() -> BTreeMap<String, String> {
    EDGES
        .iter()
        .map(|(name, program, _)| (name.to_string(), program.to_string()))
        .chain(generated_programs())
        .collect()
}

fn outside_open_types(name: &str) -> bool {
    EDGES.iter().any(|(edge, _, _)| *edge == name) && !OPEN_TYPE_EDGES.contains(&name)
}

fn is_edge_name(span: &str) -> bool {
    span.contains('-')
        && span
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn code_and_rule(code: &str) -> Option<(&str, &str)> {
    code.strip_suffix(')')
        .and_then(|code| code.split_once(" ("))
}

fn line_and_col(place: &str) -> Option<(u64, u64)> {
    let (line, col) = place.split_once(':')?;
    let number = |part: &str| part.parse::<u64>().ok().filter(|number| *number > 0);
    Some((number(line)?, number(col)?))
}

fn pinning_problems(edge: &str, code: &str, case: &str) -> Vec<String> {
    let Some((id, rule)) = code_and_rule(code) else {
        return vec![format!("`{edge}` gives `{code}`, not a code with its rule")];
    };
    let program = repo_root().join(format!("{case}.papx"));
    let expected = repo_root().join(format!("{case}.expect"));
    if !case.starts_with("conformance/") || !program.is_file() {
        return vec![format!(
            "`{edge}` names `{case}`, which is no conformance program"
        )];
    }
    let header = fs::read_to_string(&expected)
        .map_err(|error| error.to_string())
        .and_then(|text| parse_expectation(&text));
    match header {
        Ok(header)
            if header.rule == rule
                && matches!(header.expect, Expectation::Error(found) if found.id() == id) =>
        {
            Vec::new()
        }
        Ok(header) => vec![format!(
            "`{case}` pins {:?} by {}, not `{code}`",
            header.expect, header.rule
        )],
        Err(error) => vec![format!("`{case}.expect`: {error}")],
    }
}

fn row_problems(row: &Row) -> Vec<String> {
    let edge = &row.edge;
    let mut problems = Vec::new();
    if row.disposition == Disposition::Builds {
        if !outside_open_types(edge) {
            problems.push(format!(
                "`{edge}` builds, so it must be an edge of EDGES outside OPEN_TYPE_EDGES"
            ));
        }
        if !row.code.is_empty() || !row.places.is_empty() {
            problems.push(format!(
                "`{edge}` builds, so it gives no code and no places"
            ));
        }
        return problems;
    }
    let [code] = row.code.as_slice() else {
        return vec![format!(
            "`{edge}` is refused, so it gives one code, not {:?}",
            row.code
        )];
    };
    if row.places.is_empty() || !row.places.iter().all(|place| line_and_col(place).is_some()) {
        problems.push(format!(
            "`{edge}` gives places {:?}, not LINE:COL",
            row.places
        ));
    }
    if row.covered.is_empty() {
        problems.push(format!("`{edge}` names no path it covered"));
    }
    if row.still.text.trim().is_empty() {
        problems.push(format!(
            "`{edge}` says nothing of the lowering still exercised"
        ));
    }
    for name in row.still.code.iter().filter(|span| is_edge_name(span)) {
        if !outside_open_types(name) {
            problems.push(format!(
                "`{edge}` says `{name}` still exercises its lowering, which is not an edge of EDGES outside OPEN_TYPE_EDGES"
            ));
        }
    }
    if row.counterparts.is_empty() {
        problems.push(format!("`{edge}` names no written-type counterpart"));
    }
    for name in &row.counterparts {
        if !outside_open_types(name) {
            problems.push(format!(
                "`{edge}` names `{name}` as its written-type counterpart, which is not an edge of EDGES outside OPEN_TYPE_EDGES"
            ));
        }
    }
    if row.pinned_by.is_empty() {
        problems.push(format!("`{edge}` names no conformance case for `{code}`"));
    }
    for case in &row.pinned_by {
        problems.extend(pinning_problems(edge, code, case));
    }
    problems
}

fn json_reports(stdout: &[u8]) -> Result<Vec<Report>, String> {
    let document: serde_json::Value =
        serde_json::from_slice(stdout).map_err(|error| format!("check --json: {error}"))?;
    let diagnostics = document["diagnostics"]
        .as_array()
        .ok_or("check --json gave no diagnostics list")?;
    diagnostics
        .iter()
        .map(|diagnostic| {
            match (
                diagnostic["code"].as_str(),
                diagnostic["rule"].as_str(),
                diagnostic["span"]["line"].as_u64(),
                diagnostic["span"]["col"].as_u64(),
            ) {
                (Some(code), Some(rule), Some(line), Some(col)) => {
                    Ok((code.to_string(), rule.to_string(), line, col))
                }
                _ => Err(format!(
                    "a diagnostic without its code, rule, line and column: {diagnostic}"
                )),
            }
        })
        .collect()
}

fn listed_reports(row: &Row) -> Result<Vec<Report>, String> {
    let [code] = row.code.as_slice() else {
        return Err(format!("`{}` gives {:?}, not one code", row.edge, row.code));
    };
    let (id, rule) = code_and_rule(code)
        .ok_or_else(|| format!("`{}` gives `{code}`, not a code with its rule", row.edge))?;
    row.places
        .iter()
        .map(|place| {
            let (line, col) = line_and_col(place)
                .ok_or_else(|| format!("`{}` gives `{place}`, not LINE:COL", row.edge))?;
            Ok((id.to_string(), rule.to_string(), line, col))
        })
        .collect()
}

fn guide_cases(scratch: &Scratch) -> Vec<Case> {
    all_examples()
        .iter()
        .map(|example| case_of(scratch, example))
        .collect()
}

fn page_cases(scratch: &Scratch, page_name: &str, text: &str) -> Vec<Case> {
    examples(&format!("{GUIDE}/{page_name}"), text)
        .unwrap_or_else(|e| panic!("{e}"))
        .iter()
        .map(|example| case_of(scratch, example))
        .collect()
}

fn case_of(scratch: &Scratch, example: &Example) -> Case {
    let file = example.language.file();
    let folder = scratch
        .dir()
        .join("guide")
        .join(example.location.replace(['/', ':'], "-"));
    fs::create_dir_all(&folder).expect("a guide program folder");
    let program = folder.join(file);
    fs::write(&program, &example.program).expect("a guide program");
    let status = example.status.expect("a guide run has its status");
    let mut case = Case::new(example.location.clone(), &program);
    case.shown_as = file.to_string();
    case.fixtures = Some(folder);
    case.stdin = example.stdin.clone().unwrap_or_default().into_bytes();
    case.args = example.args.clone().unwrap_or_default();
    case.files = example.files.clone();
    if status == EXIT_REJECTED {
        case.check = Check::Rejects;
    }
    if let (true, Some(words)) = (shows_no_run(example), &example.command) {
        case.shown_command = Some(words[..words.len() - 1].to_vec());
    }
    case.recorded = Some(Recorded {
        status,
        stdout: example.stdout.clone().unwrap_or_default(),
        stderr: example.stderr.clone().unwrap_or_default(),
        folder: Some(
            std::iter::once((file.to_string(), example.program.clone()))
                .chain(example.files.clone())
                .collect(),
        ),
        afterwards: example.afterwards.iter().cloned().collect(),
    });
    case
}

enum Built {
    Binary(PathBuf),
    Rejected(Outcome),
}

struct BuildSettings<'a> {
    cache: &'a Path,
    rustup_root: Option<&'a Path>,
}

fn build(case: &Case, into: &Path, settings: &BuildSettings) -> Result<Built, String> {
    let binary = into.join("program");
    let generated = into.join("rust");
    let folder = into.join("build");
    prepare(case, &folder);
    let mut command = command::pappaya();
    command
        .current_dir(&folder)
        .env(CACHE_VARIABLE, settings.cache);
    if let Some(root) = settings.rustup_root {
        command.env(RUSTUP_HOME_VARIABLE, root);
    }
    let output = command
        .arg("build")
        .arg(&case.shown_as)
        .arg("-o")
        .arg(&binary)
        .arg("--emit-rust")
        .arg(&generated)
        .output()
        .map_err(|error| format!("cannot start pappaya build: {error}"))?;
    let said = text(&output.stderr);
    if output.status.code() == Some(EXIT_REJECTED) && (binary.exists() || generated.exists()) {
        return Err(format!(
            "a refused build left its binary or its Rust behind:\n{said}"
        ));
    }
    match output.status.code() {
        Some(0) if output.stdout.is_empty() && output.stderr.is_empty() => {
            let rust = fs::read_to_string(generated.join("program.rs"))
                .map_err(|error| format!("no generated Rust: {error}"))?;
            if let Some(line) = comment_line(&rust) {
                return Err(format!("the generated Rust has a comment on line {line}"));
            }
            Ok(Built::Binary(binary))
        }
        Some(EXIT_REJECTED) => Ok(Built::Rejected(Outcome {
            status: output.status,
            stdout: output.stdout,
            stderr: output.stderr,
            files: files_in(&folder),
        })),
        status => Err(format!("pappaya build exited with {status:?}:\n{said}")),
    }
}

fn comment_line(rust: &str) -> Option<usize> {
    let mut in_string = false;
    let mut escaped = false;
    let mut previous = ' ';
    let mut line = 1;
    for c in rust.chars() {
        if c == '\n' {
            line += 1;
        }
        if in_string {
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_string = false,
                _ => {}
            }
        } else if c == '"' {
            in_string = true;
        } else if previous == '/' && (c == '/' || c == '*') {
            return Some(line);
        }
        previous = if in_string { ' ' } else { c };
    }
    None
}

fn files_in(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in fs::read_dir(&current).expect("a run folder") {
            let entry_path = entry.expect("an entry").path();
            if entry_path.is_dir() {
                pending.push(entry_path);
            } else {
                let name = entry_path.strip_prefix(folder).expect("inside the folder");
                let bytes = fs::read(&entry_path).expect("a file the run left");
                found.insert(name.to_path_buf(), bytes);
            }
        }
    }
    found
}

fn copied(from: &Path, into: &Path) {
    fs::create_dir_all(into).expect("a fixture folder");
    for entry in fs::read_dir(from).expect("the fixtures") {
        let entry_path = entry.expect("an entry").path();
        let target = into.join(entry_path.file_name().expect("a name"));
        if entry_path.is_dir() {
            copied(&entry_path, &target);
        } else {
            fs::copy(&entry_path, &target).expect("a fixture");
        }
    }
}

fn refusing_stream() -> Stdio {
    let (reader, writer) = std::io::pipe().expect("a pipe");
    drop(reader);
    Stdio::from(writer)
}

fn read_only_stream(scratch: &Path) -> Stdio {
    let sink = scratch.with_extension("sink");
    fs::write(&sink, "").expect("a file to open");
    Stdio::from(fs::File::open(&sink).expect("a read-only file"))
}

fn write_only_stream(scratch: &Path) -> Stdio {
    let source = scratch.with_extension("source");
    fs::write(&source, "unread").expect("a file to open");
    Stdio::from(
        fs::OpenOptions::new()
            .write(true)
            .open(&source)
            .expect("a write-only file"),
    )
}

fn prepare(case: &Case, folder: &Path) {
    match &case.fixtures {
        Some(fixtures) => copied(fixtures, folder),
        None => fs::create_dir_all(folder).expect("a run folder"),
    }
    for (name, text) in &case.files {
        fs::write(folder.join(name), text).expect("a guide file");
    }
}

fn launched(case: &Case, program: &[&std::ffi::OsStr]) -> Command {
    if case.few_descriptors {
        let mut command = command::colourless(Command::new("sh"));
        command
            .arg("-c")
            .arg("ulimit -n 4 && exec \"$@\"")
            .arg("sh")
            .args(program);
        command
    } else {
        let mut command = command::colourless(Command::new(program[0]));
        command.args(&program[1..]);
        command
    }
}

fn run(case: &Case, program: &[&std::ffi::OsStr], scratch: &Path) -> Outcome {
    let mut command = launched(case, program);
    let folder = scratch.to_path_buf();
    prepare(case, &folder);
    let stdin_file = scratch.with_extension("stdin");
    fs::write(&stdin_file, &case.stdin).expect("standard input");
    command
        .current_dir(&folder)
        .args(&case.args)
        .stdin(fs::File::open(&stdin_file).expect("standard input"));
    match case.streams {
        Streams::Ordinary => {}
        Streams::Refusing(Stream::Stdout) => {
            command.stdout(refusing_stream());
        }
        Streams::Refusing(Stream::Stderr) => {
            command.stderr(refusing_stream());
        }
        Streams::ReadOnly(Stream::Stdout) => {
            command.stdout(read_only_stream(scratch));
        }
        Streams::ReadOnly(Stream::Stderr) => {
            command.stderr(read_only_stream(scratch));
        }
        Streams::WriteOnlyInput => {
            command.stdin(write_only_stream(scratch));
        }
    }
    let output = command.output().expect("the program starts");
    Outcome {
        status: output.status,
        stdout: output.stdout,
        stderr: output.stderr,
        files: files_in(&folder),
    }
}

fn pappaya_on<Word: AsRef<std::ffi::OsStr>>(case: &Case, words: &[Word], folder: &Path) -> Outcome {
    prepare(case, folder);
    let output = command::pappaya()
        .current_dir(folder)
        .args(words)
        .arg(&case.shown_as)
        .output()
        .expect("pappaya starts");
    Outcome {
        status: output.status,
        stdout: output.stdout,
        stderr: output.stderr,
        files: files_in(folder),
    }
}

fn json_headers(program: &str, stdout: &[u8]) -> Result<Vec<String>, String> {
    let document: serde_json::Value =
        serde_json::from_slice(stdout).map_err(|error| format!("check --json: {error}"))?;
    let diagnostics = document["diagnostics"]
        .as_array()
        .ok_or("check --json gave no diagnostics list")?;
    Ok(diagnostics
        .iter()
        .map(|diagnostic| {
            format!(
                "{program}:{}:{}: {} ({}) {}",
                diagnostic["span"]["line"],
                diagnostic["span"]["col"],
                diagnostic["code"].as_str().unwrap_or_default(),
                diagnostic["rule"].as_str().unwrap_or_default(),
                diagnostic["message"].as_str().unwrap_or_default()
            )
        })
        .collect())
}

fn json_refusals(stdout: &[u8]) -> Result<Vec<(String, u64, u64)>, String> {
    let document: serde_json::Value =
        serde_json::from_slice(stdout).map_err(|error| format!("check --json: {error}"))?;
    let refusals = document["refusals"]
        .as_array()
        .ok_or("check --json gave no refusals list")?;
    refusals
        .iter()
        .map(|refusal| {
            match (
                refusal["code"].as_str(),
                refusal["line"].as_u64(),
                refusal["col"].as_u64(),
            ) {
                (Some(code), Some(line), Some(col)) => Ok((code.to_string(), line, col)),
                _ => Err(format!(
                    "check --json gave a refusal without its code, line and col: {refusal}"
                )),
            }
        })
        .collect()
}

fn printed_headers(program: &str, stderr: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(stderr)
        .lines()
        .filter(|line| line.starts_with(&format!("{program}:")))
        .map(str::to_string)
        .collect()
}

fn agrees_with_check(case: &Case, built: &Built, work: &Path) -> Result<(), String> {
    let refused = match built {
        Built::Binary(_) => None,
        Built::Rejected(outcome) => Some(outcome),
    };
    let expected = if refused.is_some() {
        Check::Rejects
    } else {
        Check::Accepts
    };
    if case.check != expected {
        return Err(format!(
            "the check was expected to say {:?}, and build said {expected:?}",
            case.check
        ));
    }
    let plain = pappaya_on(case, &["check"], &work.join("checked"));
    if let Some(refused) = refused {
        if (refused.status, &refused.stdout, &refused.stderr)
            != (plain.status, &plain.stdout, &plain.stderr)
        {
            return Err(format!(
                "build refused the program unlike check\ncheck: {}\nbuild: {}",
                plain.described(),
                refused.described()
            ));
        }
    } else if !plain.status.success() {
        return Err(format!(
            "check refused a program build accepted\n{}",
            plain.described()
        ));
    }
    if let Some(words) = &case.shown_command {
        let shown = pappaya_on(case, words, &work.join("as-shown"));
        if shown.status != plain.status {
            return Err(format!(
                "pappaya {} said {}, plain check said {}",
                words.join(" "),
                shown.status,
                plain.status
            ));
        }
        if words.iter().any(|word| word == "--json") && case.shown_as == ENGLISH_FILE {
            json_refusals(&shown.stdout)?;
        } else if words.iter().any(|word| word == "--json") {
            let reported = json_headers(&case.shown_as, &shown.stdout)?;
            let printed = printed_headers(&case.shown_as, &plain.stderr);
            if reported != printed {
                return Err(format!(
                    "pappaya check --json reported {reported:?}, plain check printed {printed:?}"
                ));
            }
        }
    }
    Ok(())
}

fn interpreted_outcome(case: &Case, folder: &Path) -> Outcome {
    let interpreter = [
        std::ffi::OsStr::new(PAPPAYA),
        std::ffi::OsStr::new("run"),
        std::ffi::OsStr::new(&case.shown_as),
    ];
    run(case, &interpreter, folder)
}

fn shown_byte(bytes: &[u8], at: usize) -> String {
    bytes.get(at).map_or_else(
        || "the end".to_string(),
        |byte| format!("0x{byte:02x} '{}'", byte.escape_ascii()),
    )
}

fn byte_difference(field: &str, interpreted: &[u8], native: &[u8]) -> Option<String> {
    let at = interpreted
        .iter()
        .zip(native)
        .position(|(one, other)| one != other)
        .or_else(|| {
            (interpreted.len() != native.len()).then_some(interpreted.len().min(native.len()))
        })?;
    Some(format!(
        "{field} differs at byte {at}: the interpreter has {}, the native program has {}",
        shown_byte(interpreted, at),
        shown_byte(native, at)
    ))
}

fn shown_name(name: &Path) -> String {
    name.display().to_string().escape_debug().to_string()
}

fn shown_status(status: ExitStatus) -> String {
    status
        .code()
        .map_or_else(|| status.to_string(), |code| code.to_string())
}

fn differences(interpreted: &Outcome, native: &Outcome) -> Vec<String> {
    let mut found = Vec::new();
    if interpreted.status != native.status {
        found.push(format!(
            "exit status differs: the interpreter has {}, the native program has {}",
            shown_status(interpreted.status),
            shown_status(native.status)
        ));
    }
    found.extend(byte_difference(
        "stdout",
        &interpreted.stdout,
        &native.stdout,
    ));
    found.extend(byte_difference(
        "stderr",
        &interpreted.stderr,
        &native.stderr,
    ));
    let names: BTreeSet<&PathBuf> = interpreted
        .files
        .keys()
        .chain(native.files.keys())
        .collect();
    for name in names {
        let field = format!("file {}", shown_name(name));
        match (interpreted.files.get(name), native.files.get(name)) {
            (Some(one), Some(other)) => found.extend(byte_difference(&field, one, other)),
            (Some(_), None) => found.push(format!("{field} differs: only the interpreter left it")),
            (None, _) => found.push(format!("{field} differs: only the native program left it")),
        }
    }
    found
}

fn agreement(interpreted: &Outcome, native: &Outcome) -> Result<(), String> {
    if interpreted == native {
        return Ok(());
    }
    Err(format!(
        "the interpreter and the native program differ\n{}\ninterpreter: {}\nnative: {}",
        differences(interpreted, native).join("\n"),
        interpreted.described(),
        native.described()
    ))
}

fn compare(case: &Case, work: &Path, settings: &BuildSettings) -> Result<(), String> {
    fs::create_dir_all(work).map_err(|error| error.to_string())?;
    let built = build(case, work, settings)?;
    agrees_with_check(case, &built, work)?;
    let interpreted = interpreted_outcome(case, &work.join("interpreted"));
    let native = match built {
        Built::Binary(binary) => run(case, &[binary.as_os_str()], &work.join("native")),
        Built::Rejected(outcome) => outcome,
    };
    if let Some(recorded) = &case.recorded {
        let shown = match &case.shown_command {
            Some(words) => pappaya_on(case, words, &work.join("recorded")),
            None => interpreted.clone(),
        };
        if !recorded.matches(&shown) {
            return Err(format!(
                "the result differs from the recorded one\nrecorded: {recorded:?}\ngot: {}",
                shown.described()
            ));
        }
    }
    agreement(&interpreted, &native)
}

fn compare_all(cases: &[Case], scratch: &Path, settings: &BuildSettings) -> Vec<String> {
    let failures = Mutex::new(Vec::new());
    let next = Mutex::new(0usize);
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .max(2);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = {
                        let mut next = next.lock().expect("the counter");
                        let index = *next;
                        *next += 1;
                        index
                    };
                    let Some(case) = cases.get(index) else {
                        return;
                    };
                    let work = scratch.join(format!("case-{index}"));
                    if let Err(reason) = compare(case, &work, settings) {
                        failures
                            .lock()
                            .expect("the failures")
                            .push(format!("{}: {reason}", case.name));
                    }
                    let _ = fs::remove_dir_all(&work);
                }
            });
        }
    });
    let mut failures = failures.into_inner().expect("the failures");
    failures.sort();
    failures
}

fn suite_programs() -> BTreeSet<String> {
    let root = repo_root();
    let report = run_suite(&root.join("conformance"), &root.join("spec/pappaya-v0.md"));
    assert!(
        report.failed.is_empty(),
        "the conformance suite fails: {:?}",
        report.failed
    );
    report
        .passed
        .iter()
        .filter_map(|path| path.strip_prefix(&root).ok())
        .map(|path| path.display().to_string())
        .collect()
}

#[cfg(unix)]
fn differential_rustc(folder: &Path, root: &Path) -> runtime_cache::Recording {
    let finish = r#"case "$1" in
    -vV|--print) exec "$rustc" "$@" ;;
esac
cap=missing
for arg do
    shift
    if [ "$cap" = found ]; then
        [ "$arg" = warn ] || exit 64
        set -- "$@" -D warnings
        cap=replaced
    elif [ "$arg" = --cap-lints ]; then
        [ "$cap" = missing ] || exit 64
        cap=found
    else
        set -- "$@" "$arg"
    fi
done
[ "$cap" = replaced ] || exit 64
exec "$rustc" "$@""#;
    runtime_cache::in_rustup_root(
        runtime_cache::recording_rustc_finishing(folder, finish),
        root,
    )
}

#[cfg(unix)]
#[test]
fn only_the_differential_rejects_warnings_in_both_generated_crates() {
    let ordinary = Scratch::new();
    let strict = Scratch::new();
    let plain = recording_rustup_root(ordinary.dir(), &ordinary.dir().join("root"));
    let checked = differential_rustc(strict.dir(), &strict.dir().join("root"));
    let source = strict.dir().join("program with spaces.rs");
    fs::write(&source, "pub fn main() { let unused_value = 0; }").unwrap();
    for kind in ["rlib", "bin"] {
        for (compiler, succeeds) in [(&plain.rustc, true), (&checked.rustc, false)] {
            let result = Command::new(compiler)
                .args([
                    "--crate-name",
                    "sample",
                    "--cap-lints",
                    "warn",
                    "--crate-type",
                    kind,
                ])
                .arg(&source)
                .arg("--emit=metadata")
                .arg("-o")
                .arg(strict.dir().join("sample.rmeta"))
                .output()
                .unwrap();
            let diagnostic = text(&result.stderr);
            assert_eq!(result.status.success(), succeeds, "{kind}: {diagnostic}");
            assert!(
                diagnostic.contains("unused variable: `unused_value`"),
                "{diagnostic}"
            );
        }
    }
}

#[cfg(unix)]
fn compared_from_cold(
    cases: &[Case],
    scratch: &Scratch,
    cache: &Path,
) -> (Vec<String>, Vec<String>) {
    let tools = Scratch::new();
    let root = tools.dir().join("rustup-root");
    let recording = differential_rustc(tools.dir(), &root);
    let settings = BuildSettings {
        cache,
        rustup_root: Some(&root),
    };
    let (failures, held) = std::thread::scope(|scope| {
        let opener = scope.spawn(|| open_gate_once_asked(&recording, 2));
        let failures = compare_all(cases, &scratch.dir().join("work"), &settings);
        (failures, opener.join().expect("the gate opener ends"))
    });
    let mut cold_start: Vec<String> = held.err().into_iter().collect();
    let compiles = runtime_compiles(&recording.log);
    if compiles != 1 {
        cold_start.push(format!(
            "the runtime was compiled {compiles} times, not once"
        ));
    }
    (failures, cold_start)
}

#[cfg(not(unix))]
fn compared_from_cold(
    cases: &[Case],
    scratch: &Scratch,
    cache: &Path,
) -> (Vec<String>, Vec<String>) {
    let settings = BuildSettings {
        cache,
        rustup_root: None,
    };
    let failures = compare_all(cases, &scratch.dir().join("work"), &settings);
    (failures, Vec::new())
}

fn one_runtime_with_its_seal(cache: &Path) {
    let library = one_runtime_and_its_lock(cache);
    let entry = library.parent().expect("the runtime entry");
    let is_regular = |file: &Path| fs::symlink_metadata(file).is_ok_and(|found| found.is_file());
    assert!(
        is_regular(&library),
        "the runtime entry holds no library file at {}",
        library.display()
    );
    let seal = entry.join("seal");
    assert!(
        is_regular(&seal) && fs::read(&seal).is_ok_and(|bytes| !bytes.is_empty()),
        "the runtime entry holds no seal at {}",
        seal.display()
    );
    let lock = cache.join(format!(
        "{}.lock",
        entry
            .file_name()
            .expect("the runtime entry's name")
            .to_string_lossy()
    ));
    assert!(
        is_regular(&lock),
        "the runtime's lock {} is not a regular file",
        lock.display()
    );
}

fn differential_cases(scratch: &Scratch) -> Vec<Case> {
    let conformance = conformance_cases();
    let examples = example_cases();
    let grammar_gaps = grammar_gap_cases();
    assert_eq!(grammar_gaps.len(), GRAMMAR_GAP_PROGRAM_COUNT);
    let guide = guide_cases(scratch);
    let edges = edge_cases(scratch);
    let english = strict_first_english_cases(scratch);
    assert_eq!(
        english
            .iter()
            .map(|case| case.name.clone())
            .collect::<BTreeSet<_>>(),
        strict_first_english_programs(),
        "the differential test must run exactly the English cases written in strict code first"
    );
    assert_eq!(english.len(), STRICT_FIRST_ENGLISH_CASES);
    assert_eq!(
        conformance
            .iter()
            .map(|case| case.name.clone())
            .collect::<BTreeSet<_>>(),
        suite_programs(),
        "the differential test must run exactly the programs the conformance suite runs"
    );
    let mut cases = conformance;
    cases.extend(examples);
    cases.extend(grammar_gaps);
    cases.extend(guide);
    cases.extend(edges);
    cases.extend(english);
    cases
}

fn closed_heads(block: &pappaya_check::resolved::Block, name: &str) {
    use pappaya_check::resolved::Stmt;

    for statement in block {
        match statement {
            Stmt::For { list, body, .. } => {
                closed_type(&list.ty, name);
                closed_heads(body, name);
            }
            Stmt::Match { scrutinee, cases } => {
                closed_type(&scrutinee.ty, name);
                for case in cases {
                    closed_heads(&case.body, name);
                }
            }
            Stmt::While { body, .. } => closed_heads(body, name),
            Stmt::If {
                arms, otherwise, ..
            } => {
                for (_, body) in arms {
                    closed_heads(body, name);
                }
                closed_heads(otherwise, name);
            }
            Stmt::Let { .. } | Stmt::Assign { .. } | Stmt::Return { .. } | Stmt::Expr(_) => {}
        }
    }
}

fn closed_type(ty: &pappaya_check::resolved::Ty, name: &str) {
    assert!(
        !ty.has_holes() && !ty.has_failed_part(),
        "{name} has open type {ty:?}"
    );
}

#[test]
fn accepted_programs_have_closed_bindings_and_loop_and_match_heads() {
    let scratch = Scratch::new();
    for case in differential_cases(&scratch) {
        if case.check == Check::Rejects {
            continue;
        }
        let source_path = case
            .fixtures
            .as_deref()
            .unwrap_or(Path::new(""))
            .join(&case.shown_as);
        let text = fs::read_to_string(&source_path).expect("a differential source");
        let program = if source_path.extension().is_some_and(|ext| ext == "pap") {
            let file = pappaya_english::SourceFile {
                name: case.shown_as,
                text,
            };
            pappaya_english::check(&[file])
                .unwrap_or_else(|_| panic!("{} should check", case.name))
                .in_strict_code()
                .program
        } else {
            let tree = pappaya_syntax::parse(&text)
                .unwrap_or_else(|_| panic!("{} should parse", case.name));
            pappaya_check::check(&tree).unwrap_or_else(|_| panic!("{} should check", case.name))
        };
        for function in program.functions() {
            for variable in &function.variables {
                closed_type(&variable.ty, &case.name);
            }
            closed_heads(&function.body, &case.name);
        }
    }
}

#[test]
fn every_program_behaves_the_same_interpreted_and_built() {
    let scratch = Scratch::new();
    let cache = scratch.dir().join("cache");
    fs::create_dir(&cache).expect("a new, empty runtime cache");
    let mut cases = differential_cases(&scratch);
    cases.sort_by_key(|case| case.check == Check::Rejects);
    let (failures, cold_start) = compared_from_cold(&cases, &scratch, &cache);
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n\n")
    );
    assert!(
        cold_start.is_empty(),
        "the race for the first runtime went wrong: {cold_start:?}"
    );
    one_runtime_with_its_seal(&cache);
}

const SMALL_PROGRAM: &str = "```papx\nfunction main() {}\n```\n\n";
const STATUS_ZERO: &str = "```status\n0\n```\n";

fn one_guide_case(page: &str) -> Case {
    let scratch = Scratch::new();
    let mut cases = page_cases(&scratch, "page.md", page);
    assert_eq!(cases.len(), 1, "one program on the page");
    cases.remove(0)
}

#[test]
fn two_scratch_folders_are_apart_and_one_drop_keeps_the_other() {
    let first = Scratch::new();
    let second = Scratch::new();
    assert_ne!(first.dir(), second.dir());
    let kept = second.file("kept.txt", "kept");
    drop(first);
    assert_eq!(fs::read_to_string(kept).expect("still there"), "kept");
}

#[test]
fn a_guide_file_with_no_final_newline_is_given_without_one() {
    let case = one_guide_case(&format!(
        "{SMALL_PROGRAM}```file scores.txt no-newline\nAnn 72\nbad\n```\n{STATUS_ZERO}"
    ));
    assert_eq!(
        case.files,
        [("scores.txt".to_string(), "Ann 72\nbad".to_string())]
    );
}

#[test]
fn standard_input_that_looks_like_a_diagnostic_leaves_the_program_accepted() {
    let case = one_guide_case(&format!(
        "{SMALL_PROGRAM}```stdin\nexample.papx:1:1: E0100 (R1) sample\n```\n{STATUS_ZERO}"
    ));
    assert_eq!(case.check, Check::Accepts);
    assert_eq!(case.stdin, b"example.papx:1:1: E0100 (R1) sample\n");
}

#[test]
fn a_guide_case_carries_what_the_guide_says_it_prints_writes_and_exits_with() {
    let case = one_guide_case(&format!(
        "{SMALL_PROGRAM}```stdout\nhello\n```\n\n```stderr\nno\n```\n\n```status\n3\n```\n"
    ));
    let recorded = case.recorded.expect("a recorded result");
    assert_eq!(
        (recorded.status, &*recorded.stdout, &*recorded.stderr),
        (3, "hello\n", "no\n")
    );
    assert_eq!(case.check, Check::Rejects);
}

fn left_behind(program: &str, note: &str) -> Outcome {
    Outcome {
        status: ExitStatus::default(),
        stdout: Vec::new(),
        stderr: Vec::new(),
        files: BTreeMap::from([
            (PathBuf::from(PROGRAM_FILE), program.as_bytes().to_vec()),
            (PathBuf::from("note.txt"), note.as_bytes().to_vec()),
        ]),
    }
}

#[test]
fn a_guide_file_given_before_and_expected_after_is_held_to_what_it_holds_after() {
    let given = "```file note.txt\nold\n```\n\n";
    let afterwards = "```file-after note.txt\nnew\n```\n\n";
    for page in [
        format!("{SMALL_PROGRAM}{given}{afterwards}{STATUS_ZERO}"),
        format!("{SMALL_PROGRAM}{afterwards}{given}{STATUS_ZERO}"),
    ] {
        let case = one_guide_case(&page);
        assert_eq!(case.files, [("note.txt".to_string(), "old\n".to_string())]);
        let recorded = case.recorded.expect("a recorded result");
        let program = "function main() {}\n";
        assert!(!recorded.matches(&left_behind(program, "old\n")), "{page}");
        assert!(recorded.matches(&left_behind(program, "new\n")), "{page}");
    }
}

const PRINTS_AND_WRITES: &str = "```papx\nfunction main(out: Stdout, fs: Fs) -> Result[Unit, IoError] {\n    write_file(fs, \"note.txt\", \"hello\")?;\n    print(out, \"hello\");\n    return Ok(());\n}\n```\n\n```status\n0\n```\n";

fn an_interpreted_outcome() -> Outcome {
    let scratch = Scratch::new();
    let case = page_cases(&scratch, "page.md", PRINTS_AND_WRITES)
        .pop()
        .expect("one program on the page");
    let outcome = interpreted_outcome(&case, &scratch.dir().join("interpreted"));
    assert_eq!(
        (
            outcome.status.code(),
            &*outcome.stdout,
            outcome.files.get(Path::new("note.txt")).map(Vec::as_slice)
        ),
        (Some(0), &b"hello\n"[..], Some(&b"hello"[..])),
        "{}",
        outcome.described()
    );
    assert_eq!(agreement(&outcome, &outcome.clone()), Ok(()));
    outcome
}

fn reported_differences(interpreted: &Outcome, native: &Outcome) -> Vec<String> {
    let said = agreement(interpreted, native).expect_err("the planted difference is reported");
    let mut lines = said.lines();
    assert_eq!(
        lines.next(),
        Some("the interpreter and the native program differ"),
        "{said}"
    );
    lines
        .take_while(|line| !line.starts_with("interpreter: "))
        .map(str::to_string)
        .collect()
}

#[test]
fn a_native_program_that_prints_one_other_byte_differs_in_its_standard_output() {
    let interpreted = an_interpreted_outcome();
    let mut native = interpreted.clone();
    native.stdout[1] = b'a';
    assert_eq!(
        reported_differences(&interpreted, &native),
        ["stdout differs at byte 1: the interpreter has 0x65 'e', the native program has 0x61 'a'"]
    );
}

#[cfg(unix)]
fn exited_with(code: i32) -> ExitStatus {
    use std::os::unix::process::ExitStatusExt;
    ExitStatus::from_raw(code << 8)
}

#[cfg(unix)]
#[test]
fn a_native_program_that_exits_with_another_status_differs_in_its_exit_status() {
    let interpreted = an_interpreted_outcome();
    let mut native = interpreted.clone();
    native.status = exited_with(1);
    assert_eq!(
        reported_differences(&interpreted, &native),
        ["exit status differs: the interpreter has 0, the native program has 1"]
    );
}

#[test]
fn a_native_program_that_writes_one_other_byte_differs_in_that_file() {
    let interpreted = an_interpreted_outcome();
    let mut native = interpreted.clone();
    native
        .files
        .get_mut(Path::new("note.txt"))
        .expect("the written file")[0] = b'j';
    assert_eq!(
        reported_differences(&interpreted, &native),
        [
            "file note.txt differs at byte 0: the interpreter has 0x68 'h', the native program has 0x6a 'j'"
        ]
    );
}

#[test]
fn a_native_program_that_stops_short_or_leaves_another_file_is_reported_with_what_is_missing() {
    let interpreted = an_interpreted_outcome();
    let mut native = interpreted.clone();
    native.stdout.pop();
    native.files.remove(Path::new("note.txt"));
    native
        .files
        .insert(PathBuf::from("other.txt"), b"x".to_vec());
    assert_eq!(
        reported_differences(&interpreted, &native),
        [
            "stdout differs at byte 5: the interpreter has 0x0a '\\n', the native program has the end",
            "file note.txt differs: only the interpreter left it",
            "file other.txt differs: only the native program left it",
        ]
    );
}

#[test]
fn a_file_name_holding_a_line_end_is_reported_on_one_line() {
    let interpreted = an_interpreted_outcome();
    let mut native = interpreted.clone();
    native
        .files
        .insert(PathBuf::from("two\nlines.txt"), b"x".to_vec());
    assert_eq!(
        reported_differences(&interpreted, &native),
        ["file two\\nlines.txt differs: only the native program left it"]
    );
}

#[test]
fn the_open_type_edges_are_the_refused_rows_of_their_table() {
    let rows = dispositions().unwrap_or_else(|problem| panic!("{problem}"));
    let open: BTreeSet<&str> = OPEN_TYPE_EDGES.into_iter().collect();
    assert_eq!(
        open.len(),
        OPEN_TYPE_EDGES.len(),
        "OPEN_TYPE_EDGES names an edge twice"
    );
    let named: BTreeSet<&str> = rows.iter().map(|row| row.edge.as_str()).collect();
    assert_eq!(named.len(), rows.len(), "the table names an edge twice");
    let refused: BTreeSet<&str> = rows
        .iter()
        .filter(|row| row.disposition == Disposition::Refused)
        .map(|row| row.edge.as_str())
        .collect();
    assert_eq!(
        refused, open,
        "OPEN_TYPE_EDGES must be the refused rows of the table"
    );
    let problems: Vec<String> = rows.iter().flat_map(row_problems).collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_refused_open_type_edge_is_refused_with_its_code_at_its_places() {
    let rows = dispositions().unwrap_or_else(|problem| panic!("{problem}"));
    let programs = edge_programs();
    let scratch = Scratch::new();
    let mut problems = Vec::new();
    let refused: Vec<&Row> = rows
        .iter()
        .filter(|row| row.disposition == Disposition::Refused)
        .collect();
    assert!(!refused.is_empty(), "the table marks no edge refused");
    for row in refused {
        let Some(program) = programs.get(&row.edge) else {
            problems.push(format!("`{}` names no edge", row.edge));
            continue;
        };
        let wanted = match listed_reports(row) {
            Ok(wanted) => wanted,
            Err(problem) => {
                problems.push(problem);
                continue;
            }
        };
        let shown = format!("{}.papx", row.edge);
        scratch.file(&shown, program);
        let output = command::pappaya()
            .current_dir(scratch.dir())
            .args(["check", "--json"])
            .arg(&shown)
            .output()
            .expect("pappaya check starts");
        let found = json_reports(&output.stdout);
        if output.status.code() != Some(EXIT_REJECTED) || found.as_ref() != Ok(&wanted) {
            problems.push(format!(
                "`{}`: check --json gave {} with {found:?}; the table says status {EXIT_REJECTED} with {wanted:?}",
                row.edge,
                shown_status(output.status)
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn chapter_one(name: &str) -> String {
    fs::read_to_string(
        repo_root()
            .join("crates/pappaya-cli/tests/chapter-one")
            .join(name),
    )
    .expect("a chapter 1 program")
}

fn printed_by(scratch: &Scratch, words: &[&str], program: &str) -> String {
    let folder = scratch.dir().join(words.join("-"));
    fs::create_dir_all(&folder).expect("a folder for the command");
    fs::write(folder.join(ENGLISH_FILE), program).expect("the program");
    let output = Command::new(PAPPAYA)
        .current_dir(&folder)
        .args(words)
        .arg(ENGLISH_FILE)
        .output()
        .expect("pappaya starts");
    String::from_utf8(output.stdout).expect("text")
}

#[test]
fn an_english_guide_page_builds_and_agrees_with_its_run_under_each_way_it_is_run() {
    let scratch = Scratch::new();
    let cache = scratch.dir().join("cache");
    fs::create_dir(&cache).expect("a new, empty runtime cache");
    let settings = BuildSettings {
        cache: &cache,
        rustup_root: None,
    };
    let sum = chapter_one("sum.pap");
    let refused = chapter_one("sum-refused.pap");
    let json = "```command\npappaya check --json example.pap\n```\n";
    let pages = [
        format!("```pap\n{sum}```\n```stdout\n55\n```\n{STATUS_ZERO}"),
        format!(
            "```pap\n{sum}```\n```command\npappaya build example.pap -o adder\n```\n```stdout\n55\n```\n{STATUS_ZERO}"
        ),
        format!("```pap\n{sum}```\n{json}```stdout\n{{\"refusals\":[]}}\n```\n{STATUS_ZERO}"),
        format!(
            "```pap\n{refused}```\n{json}```stdout\n{}```\n```status\n3\n```\n",
            printed_by(&scratch, &["check", "--json"], &refused)
        ),
        format!(
            "```pap\n{sum}```\n```command\npappaya explain example.pap\n```\n```stdout\n{}```\n{STATUS_ZERO}",
            printed_by(&scratch, &["explain"], &sum)
        ),
    ];
    for (index, page) in pages.iter().enumerate() {
        let cases = page_cases(&scratch, "99-probe.md", page);
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].shown_as, ENGLISH_FILE);
        let work = scratch.dir().join(format!("work-{index}"));
        assert_eq!(compare(&cases[0], &work, &settings), Ok(()), "{page}");
    }
}
