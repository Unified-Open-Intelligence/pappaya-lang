mod common;
mod english_cases;
mod english_example_runs;
mod example_runs;
mod guide_examples;
mod root;

use std::cell::RefCell;
use std::fs;
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use common::{Scratch, text};
use english_cases::{Case, EnglishSource, STRICT_FILE, cases};
use english_example_runs::english_example_runs;
use example_runs::EXAMPLE_RUNS;
use guide_examples::{ENGLISH_FILE, Example, Language, all_examples, examples, shows_no_run};
use pappaya_check::{BuiltinReturns, BuiltinSlot, LaterBuiltin, with_later_builtins};
use pappaya_cli::commands::{EXIT_REJECTED, run_strict};
use pappaya_cli::conformance::{Expectation, Header, parse_expectation, run_case, run_suite};
use pappaya_cli::english::run_english;
use pappaya_english::{
    Readings, Refusal, SourceFile, Synonym, english_files_in, say_back, with_synonyms,
};
use pappaya_fixtures::boundaries::programs as boundary_programs;
use pappaya_interp::{Stream, SystemHost};
use pappaya_syntax::ast::Mode;
use pappaya_syntax::{parse, render};
use root::repo_root;

const TWICE: LaterBuiltin = LaterBuiltin {
    name: "twice",
    params: &[(Mode::Read, BuiltinSlot::Int)],
    returns: BuiltinReturns::Int,
    definition: "function twice(n: Int) -> Int {\n    return n * 2;\n}\n",
};
const LOWERCASE: Synonym = Synonym {
    words: "lowercase",
    builtin: "to_lower",
};
const LOWERCASE_AS_TRIM: Synonym = Synonym {
    words: "lowercase",
    builtin: "trim",
};
const GREET: Synonym = Synonym {
    words: "greet",
    builtin: "to_lower",
};
const GREET_THE_TRIMMED: Synonym = Synonym {
    words: "greet using the result of trim",
    builtin: "to_lower",
};
const NEW_NAMES: Extras = Extras {
    builtins: &[TWICE],
    synonyms: &[LOWERCASE],
};
const A_NAME_THE_CORPUS_DEFINES: Extras = Extras {
    builtins: &[],
    synonyms: &[GREET],
};
const A_LONGER_SPLIT: Extras = Extras {
    builtins: &[],
    synonyms: &[GREET_THE_TRIMMED],
};
const TWO_SYNONYMS_SPELT_ALIKE: Extras = Extras {
    builtins: &[],
    synonyms: &[LOWERCASE, LOWERCASE_AS_TRIM],
};
const NO_NEW_NAMES: Extras = Extras {
    builtins: &[],
    synonyms: &[],
};

const CONFORMANCE: &str = "conformance";
const STRICT_SPEC: &str = "spec/pappaya-v0.md";
const R11_CASES: &str = "conformance/r11-top-level";
const OWN_TWICE: &str = "own-function-named-like-a-later-built-in.papx";
const LATER_TWICE: &str = "later-built-in-used.papx";
const LATER_TWICE_WITH_THE_TEST_BUILT_IN: &str = "rule: R11\nexpect: exit 0\nstdout: 6\\n\n";
const RESERVED_LEN: &str = "builtin-name.papx";
const ENGLISH_CASES: &str = "spec/english-conformance";
const RESERVED_TRIM: &str = "e4-procedure-named-like-a-built-in.pap";
const RESERVED_TO_LOWER: &str = "e4-procedure-named-to-lower.pap";
const GREETS: &str = "e9-procedure.pap";
const GREETING_SENTENCE: &str = "Greet using \"Bo\".";
const GREETS_THE_TRIMMED: &str = "To greet using who (text):\n1. Say \"Hello, \" followed by the who.\nGreet using the result of trim using \" Bo \".\n";
const GREETS_THE_TRIMMED_IN_CASES: &str = "To greet using who (text):\n1. Say \"Hello, \" followed by the who.\nDepending on 1:\n1. If it is 1, greet using the result of trim using \" Bo \".\n2. Otherwise, greet using the result of trim using \" Bo \".\n";
const CASE_GREETING_THE_TRIMMED: &str =
    "1. If it is 1, greet using the result of trim using \" Bo \".";
const OTHERWISE_GREETING_THE_TRIMMED: &str =
    "2. Otherwise, greet using the result of trim using \" Bo \".";
const GREETING_THE_TRIMMED: &str = "Greet using the result of trim using \" Bo \".";
const OWN_LOWERCASE: &str = "To lowercase using t (text), giving text:\n1. Give back the t.\nSay the result of lowercase using \"ABC\".\n";
const SAYS_LOWERCASE: &str = "Say the result of lowercase using \"ABC\".\n";
const LOWERCASE_SENTENCE: &str = "Say the result of lowercase using \"ABC\".";
const OWN_QUOTED_TWICE: &str = "To 'twice' using n (number), giving number:\n1. Give back the n plus 1.\nSay the result of 'twice' using 3.\n";
const SAYS_QUOTED_TWICE: &str = "Say the result of 'twice' using 3.\n";
const STRICT_LATER_TWICE: &str =
    "function main(out_0: Stdout) {\n    print(out_0, to_string(twice(3)));\n}\n";
const SAID_BACK: &str = "said-back.pap";
const EXAMPLES: &str = "examples";
const EXAMPLE_DATA: &str = "data";
const TEST_NAMES_FEATURE: &str = "test-names";
const CRATES_WITH_TEST_NAMES: [&str; 2] = ["pappaya-check", "pappaya-english"];

struct Extras {
    builtins: &'static [LaterBuiltin],
    synonyms: &'static [Synonym],
}

impl Extras {
    fn apply<T>(&self, run: impl FnOnce() -> T) -> T {
        with_later_builtins(self.builtins, || {
            with_synonyms(self.synonyms, Readings::AllKept, run)
        })
    }
}

enum Source {
    Strict(String),
    English(Vec<SourceFile>),
}

#[derive(Default)]
struct Setup {
    args: Vec<String>,
    stdin: Vec<u8>,
    files: Vec<(String, String)>,
    folder: Option<PathBuf>,
    closed: Option<Stream>,
}

#[derive(Debug, PartialEq)]
struct Ran {
    status: u8,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

enum Expected {
    Passes(Header),
    Runs(Ran),
    Unstated,
}

struct Program {
    name: String,
    file: String,
    source: Source,
    setup: Setup,
    expected: Expected,
}

#[derive(Debug, PartialEq)]
struct Refused {
    code: &'static str,
    at: String,
    sentence: String,
    message: String,
}

impl From<Box<Refusal>> for Refused {
    fn from(refusal: Box<Refusal>) -> Refused {
        Refused {
            code: refusal.kind.id(),
            at: refusal.at.to_string(),
            sentence: refusal.sentence,
            message: refusal.message,
        }
    }
}

#[derive(Debug, PartialEq)]
struct Seen {
    strict: Result<String, Refused>,
    said: Option<Vec<String>>,
    said_reads_as: Option<Result<String, Refused>>,
    ran: Ran,
}

struct Difference {
    program: String,
    part: &'static str,
    sentence: Option<String>,
    before: String,
    after: String,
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

struct Refusing;

impl Write for Refusing {
    fn write(&mut self, _bytes: &[u8]) -> io::Result<usize> {
        Err(io::Error::from(io::ErrorKind::BrokenPipe))
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::BrokenPipe))
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn shown(path: &Path) -> String {
    let root = fs::canonicalize(repo_root()).expect("the repository");
    let full = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    full.strip_prefix(root)
        .unwrap_or(&full)
        .display()
        .to_string()
}

fn sorted_entries(folder: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        .map(|entry| entry.expect("a folder entry").path())
        .collect();
    paths.sort();
    paths
}

fn accepted(header: &Header) -> bool {
    !matches!(header.expect, Expectation::Error(_) | Expectation::Fix(_))
}

fn header_of(case: &Path) -> Header {
    parse_expectation(&read(&case.with_extension("expect")))
        .unwrap_or_else(|problem| panic!("{}: {problem}", case.display()))
}

fn conformance_cases_the_suite_passes() -> Vec<PathBuf> {
    let report = run_suite(
        &repo_root().join(CONFORMANCE),
        &repo_root().join(STRICT_SPEC),
    );
    assert!(
        report.failed.is_empty(),
        "the conformance suite fails as shipped: {:?}",
        report.failed
    );
    report.passed
}

fn conformance_programs() -> Vec<Program> {
    conformance_cases_the_suite_passes()
        .into_iter()
        .filter_map(|case| {
            let header = header_of(&case);
            accepted(&header).then(|| Program {
                name: shown(&case),
                file: shown(&case),
                source: Source::Strict(read(&case)),
                setup: Setup {
                    args: header.setup.args.clone(),
                    stdin: header.setup.stdin.clone().into_bytes(),
                    files: Vec::new(),
                    folder: None,
                    closed: header.setup.closed,
                },
                expected: Expected::Passes(header),
            })
        })
        .collect()
}

fn english_folder(folder: &Path) -> Vec<SourceFile> {
    english_files_in(folder)
        .unwrap_or_else(|_| panic!("{} holds an English program", folder.display()))
        .into_iter()
        .map(|name| SourceFile {
            text: read(&folder.join(&name)),
            name,
        })
        .collect()
}

fn english_of(case: &Case) -> (String, Vec<SourceFile>) {
    let dir = &case.dir;
    let pap = format!("{}.pap", case.name);
    match case.english_source() {
        EnglishSource::File => (
            shown(&dir.join(&pap)),
            vec![SourceFile {
                text: read(&dir.join(&pap)),
                name: pap,
            }],
        ),
        EnglishSource::Folder => (
            shown(&dir.join(&case.name)),
            english_folder(&dir.join(&case.name)),
        ),
        EnglishSource::Says => (
            format!("{} says", shown(&dir.join(format!("{}.expect", case.name)))),
            vec![SourceFile {
                name: pap,
                text: case.tagged("says:").join("\n") + "\n",
            }],
        ),
    }
}

fn case_setup(case: &Case) -> Setup {
    Setup {
        args: case.tagged("argument:"),
        stdin: case.input().into_bytes(),
        files: case.named("file:"),
        folder: None,
        closed: None,
    }
}

fn case_run(case: &Case) -> Ran {
    Ran {
        status: u8::try_from(case.status()).expect("a status from 0 to 255"),
        stdout: case.stream_text("output:", "output").into_bytes(),
        stderr: case.stream_text("error:", "error").into_bytes(),
    }
}

fn strict_name(case: &Case) -> String {
    let papx = case.dir.join(format!("{}.papx", case.name));
    match papx.exists() {
        true => shown(&papx),
        false => format!(
            "{} strict",
            shown(&case.dir.join(format!("{}.expect", case.name)))
        ),
    }
}

fn english_programs(inputs: &[Case]) -> Vec<Program> {
    let mut programs = Vec::new();
    for case in inputs.iter().filter(|case| case.accepted()) {
        let (name, files) = english_of(case);
        programs.push(Program {
            file: name.clone(),
            name,
            source: Source::English(files),
            setup: case_setup(case),
            expected: Expected::Runs(case_run(case)),
        });
        let strict = case
            .strict_program()
            .unwrap_or_else(|| panic!("{}: an accepted case gives its strict code", case.name));
        programs.push(Program {
            name: strict_name(case),
            file: STRICT_FILE.to_string(),
            source: Source::Strict(strict),
            setup: case_setup(case),
            expected: Expected::Runs(Ran {
                stderr: case.strict_error().into_bytes(),
                ..case_run(case)
            }),
        });
    }
    programs
}

fn guide_setup(example: &Example) -> Setup {
    Setup {
        args: example.args.clone().unwrap_or_default(),
        stdin: example.stdin.clone().unwrap_or_default().into_bytes(),
        files: example.files.clone(),
        folder: None,
        closed: None,
    }
}

fn guide_run(example: &Example) -> Expected {
    match (shows_no_run(example), example.status) {
        (false, Some(status)) => Expected::Runs(Ran {
            status: u8::try_from(status).expect("a status from 0 to 255"),
            stdout: example.stdout.clone().unwrap_or_default().into_bytes(),
            stderr: example.stderr.clone().unwrap_or_default().into_bytes(),
        }),
        _ => Expected::Unstated,
    }
}

fn guide_source(example: &Example) -> Source {
    match example.language {
        Language::Strict => Source::Strict(example.program.clone()),
        Language::English => Source::English(vec![SourceFile {
            name: ENGLISH_FILE.to_string(),
            text: example.program.clone(),
        }]),
    }
}

fn guide_program(example: &Example) -> Program {
    Program {
        name: example.location.clone(),
        file: example.language.file().to_string(),
        source: guide_source(example),
        setup: guide_setup(example),
        expected: guide_run(example),
    }
}

fn guide_programs() -> Vec<Program> {
    let mut programs = Vec::new();
    for example in all_examples() {
        programs.push(guide_program(&example));
        for (case, english) in &example.english {
            let pap = format!("{case}.pap");
            programs.push(Program {
                name: format!("{} pap {case}", example.location),
                file: pap.clone(),
                source: Source::English(vec![SourceFile {
                    name: pap,
                    text: english.clone(),
                }]),
                setup: guide_setup(&example),
                expected: Expected::Unstated,
            });
        }
    }
    programs
}

fn copy_folder(from: &Path, into: &Path) {
    fs::create_dir_all(into).expect("a folder in the run's folder");
    for entry in sorted_entries(from) {
        let target = into.join(entry.file_name().expect("a name"));
        if entry.is_dir() {
            copy_folder(&entry, &target);
        } else {
            fs::copy(&entry, &target).expect("a copied file");
        }
    }
}

fn example_programs() -> Vec<Program> {
    let examples = repo_root().join(EXAMPLES);
    EXAMPLE_RUNS
        .iter()
        .map(|example| Program {
            name: format!("{EXAMPLES}/{} {}", example.program, example.args.join(" ")),
            file: example.program.to_string(),
            source: Source::Strict(read(&examples.join(example.program))),
            setup: Setup {
                args: example.args.iter().map(|arg| (*arg).to_string()).collect(),
                stdin: example.stdin.map_or_else(Vec::new, |file| {
                    fs::read(examples.join(file)).expect("an example's input")
                }),
                files: Vec::new(),
                folder: Some(examples.join(EXAMPLE_DATA)),
                closed: None,
            },
            expected: Expected::Runs(Ran {
                status: u8::try_from(example.status).expect("a status from 0 to 255"),
                stdout: example.stdout.as_bytes().to_vec(),
                stderr: example.stderr.as_bytes().to_vec(),
            }),
        })
        .collect()
}

fn english_example_programs() -> Vec<Program> {
    let examples = repo_root().join(EXAMPLES);
    english_example_runs()
        .iter()
        .map(|example| Program {
            name: format!("{EXAMPLES}/{} {}", example.program, example.args.join(" ")),
            file: example.program.to_string(),
            source: Source::English(vec![SourceFile {
                name: example.program.to_string(),
                text: read(&examples.join(example.program)),
            }]),
            setup: Setup {
                args: example.args.iter().map(|arg| (*arg).to_string()).collect(),
                stdin: example.stdin.map_or_else(Vec::new, |file| {
                    fs::read(examples.join(file)).expect("an example's input")
                }),
                files: Vec::new(),
                folder: Some(examples.join(EXAMPLE_DATA)),
                closed: None,
            },
            expected: Expected::Runs(Ran {
                status: u8::try_from(example.status).expect("a status from 0 to 255"),
                stdout: example.stdout.as_bytes().to_vec(),
                stderr: example.stderr.as_bytes().to_vec(),
            }),
        })
        .collect()
}

fn corpus() -> Vec<Program> {
    [
        conformance_programs(),
        english_programs(&cases()),
        guide_programs(),
        example_programs(),
        english_example_programs(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn output(closed: Option<Stream>, stream: Stream, recorded: &Recorded) -> Box<dyn Write> {
    if closed == Some(stream) {
        Box::new(Refusing)
    } else {
        Box::new(recorded.clone())
    }
}

fn ran(program: &Program) -> Ran {
    let scratch = Scratch::new();
    for (name, text) in &program.setup.files {
        scratch.file(name, text);
    }
    if let Some(folder) = &program.setup.folder {
        let name = folder.file_name().expect("a folder name");
        copy_folder(folder, &scratch.dir().join(name));
    }
    let stdout = Recorded::default();
    let stderr = Recorded::default();
    let closed = program.setup.closed;
    let mut host = SystemHost::with_streams(
        program.setup.args.clone(),
        Cursor::new(program.setup.stdin.clone()),
        output(closed, Stream::Stdout, &stdout),
        output(closed, Stream::Stderr, &stderr),
    )
    .working_in(scratch.dir().to_path_buf());
    let mut errors = output(closed, Stream::Stderr, &stderr);
    let status = match &program.source {
        Source::Strict(text) => run_strict(Path::new(&program.file), text, &mut host, &mut errors),
        Source::English(files) => run_english(files, &mut host, &mut errors, &pappaya_check::check),
    };
    drop(host);
    Ran {
        status,
        stdout: stdout.0.take(),
        stderr: stderr.0.take(),
    }
}

fn strict_of(source: &Source) -> Result<String, Refused> {
    match source {
        Source::Strict(text) => Ok(text.clone()),
        Source::English(files) => pappaya_english::read(files)
            .map(|program| render(&program))
            .map_err(Refused::from),
    }
}

fn said_back(strict: &str) -> Option<Vec<String>> {
    let program = parse(strict).ok()?;
    pappaya_check::check(&program).ok()?;
    Some(say_back(&program))
}

fn read_back(said: &[String]) -> Result<String, Refused> {
    let files = [SourceFile {
        name: SAID_BACK.to_string(),
        text: said.join("\n") + "\n",
    }];
    pappaya_english::read(&files)
        .map(|program| render(&program))
        .map_err(Refused::from)
}

fn seen(program: &Program) -> Seen {
    let strict = strict_of(&program.source);
    let said = strict.as_ref().ok().and_then(|strict| said_back(strict));
    let said_reads_as = said.as_deref().map(read_back);
    Seen {
        strict,
        said,
        said_reads_as,
        ran: ran(program),
    }
}

fn refused_sentence(reading: Option<&Result<String, Refused>>) -> Option<String> {
    reading
        .and_then(|reading| reading.as_ref().err())
        .map(|refused| refused.sentence.clone())
}

fn differences(corpus: &[Program], extras: &Extras) -> Vec<Difference> {
    let mut found = Vec::new();
    for program in corpus {
        let before = NO_NEW_NAMES.apply(|| seen(program));
        let after = extras.apply(|| seen(program));
        let parts: [(&'static str, String, String, Option<String>); 4] = [
            (
                "strict code",
                format!("{:?}", before.strict),
                format!("{:?}", after.strict),
                refused_sentence(Some(&after.strict)),
            ),
            (
                "say-back",
                format!("{:?}", before.said),
                format!("{:?}", after.said),
                None,
            ),
            (
                "say-back read back",
                format!("{:?}", before.said_reads_as),
                format!("{:?}", after.said_reads_as),
                refused_sentence(after.said_reads_as.as_ref()),
            ),
            (
                "pappaya run",
                format!("{:?}", before.ran),
                format!("{:?}", after.ran),
                None,
            ),
        ];
        for (part, before, after, sentence) in parts {
            if before != after {
                found.push(Difference {
                    program: program.name.clone(),
                    part,
                    sentence,
                    before,
                    after,
                });
            }
        }
    }
    found
}

fn report(differences: &[Difference]) -> String {
    differences
        .iter()
        .map(|difference| {
            format!(
                "{}: the {} changed at {:?}:\n  as shipped: {}\n  with new names: {}",
                difference.program,
                difference.part,
                difference.sentence,
                difference.before,
                difference.after
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn baseline_problem(program: &Program) -> Option<String> {
    match &program.expected {
        Expected::Passes(header) => {
            let Source::Strict(text) = &program.source else {
                return Some(format!(
                    "{}: a conformance case is strict code",
                    program.name
                ));
            };
            run_case(text, header)
                .err()
                .map(|problem| format!("{}: {problem}", program.name))
        }
        Expected::Runs(wanted) => {
            let found = ran(program);
            (found != *wanted).then(|| {
                format!(
                    "{}: ran with status {}, stdout {:?}, stderr {:?}; its fixture says status {}, stdout {:?}, stderr {:?}",
                    program.name,
                    found.status,
                    text(&found.stdout),
                    text(&found.stderr),
                    wanted.status,
                    text(&wanted.stdout),
                    text(&wanted.stderr)
                )
            })
        }
        Expected::Unstated => None,
    }
}

fn strict_case(name: &str) -> Program {
    let case = repo_root().join(R11_CASES).join(name);
    Program {
        name: shown(&case),
        file: shown(&case),
        source: Source::Strict(read(&case)),
        setup: Setup::default(),
        expected: Expected::Unstated,
    }
}

fn english_text(name: &str, text: &str) -> Program {
    Program {
        name: name.to_string(),
        file: name.to_string(),
        source: Source::English(vec![SourceFile {
            name: name.to_string(),
            text: text.to_string(),
        }]),
        setup: Setup::default(),
        expected: Expected::Unstated,
    }
}

fn english_case(name: &str) -> Program {
    english_text(name, &read(&repo_root().join(ENGLISH_CASES).join(name)))
}

fn stdout_of(ran: &Ran) -> String {
    text(&ran.stdout)
}

fn check_codes(program: &Program) -> Vec<&'static str> {
    let Source::Strict(text) = &program.source else {
        panic!("{} is strict code", program.name);
    };
    match pappaya_check::check(&parse(text).expect("the case parses")) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.iter().map(|d| d.code.id()).collect(),
    }
}

fn refusal_code(program: &Program) -> Option<&'static str> {
    strict_of(&program.source).err().map(|refused| refused.code)
}

fn names(programs: &[Program]) -> Vec<String> {
    programs
        .iter()
        .map(|program| program.name.clone())
        .collect()
}

#[test]
fn the_corpus_holds_every_accepted_case_guide_program_and_example_run() {
    let corpus = names(&corpus());
    let passed = conformance_cases_the_suite_passes();
    let strict_cases: Vec<String> = passed
        .iter()
        .filter(|case| accepted(&header_of(case)))
        .map(|case| shown(case))
        .collect();
    assert!(passed.len() > strict_cases.len());
    let accepted_english: Vec<Case> = cases().into_iter().filter(Case::accepted).collect();
    let mut wanted = strict_cases.clone();
    let (mut files, mut folders, mut says, mut companions) = (0, 0, 0, 0);
    for case in &accepted_english {
        match case.english_source() {
            EnglishSource::File => files += 1,
            EnglishSource::Folder => folders += 1,
            EnglishSource::Says => says += 1,
        }
        if !case.dir.join(format!("{}.papx", case.name)).exists() {
            companions += 1;
        }
        wanted.push(english_of(case).0);
        wanted.push(strict_name(case));
    }
    assert!(files > 0 && folders > 0 && says > 0 && companions > 0);
    assert_eq!(files + folders + says, accepted_english.len());
    let guide = all_examples();
    let drafts: usize = guide.iter().map(|example| example.english.len()).sum();
    assert!(drafts > 0);
    for example in &guide {
        wanted.push(example.location.clone());
        for (case, _) in &example.english {
            wanted.push(format!("{} pap {case}", example.location));
            assert!(
                accepted_english
                    .iter()
                    .any(|accepted| accepted.name == *case),
                "{}: the guide's English draft names `{case}`, which is no accepted case",
                example.location
            );
        }
    }
    for example in &EXAMPLE_RUNS {
        wanted.push(format!(
            "{EXAMPLES}/{} {}",
            example.program,
            example.args.join(" ")
        ));
    }
    let english_runs = english_example_runs();
    for example in &english_runs {
        wanted.push(format!(
            "{EXAMPLES}/{} {}",
            example.program,
            example.args.join(" ")
        ));
    }
    assert_eq!(corpus, wanted);
    assert_eq!(
        corpus.len(),
        strict_cases.len()
            + 2 * accepted_english.len()
            + guide.len()
            + drafts
            + EXAMPLE_RUNS.len()
            + english_runs.len()
    );
    let own_twice = format!("{R11_CASES}/{OWN_TWICE}");
    assert!(corpus.contains(&own_twice));
    let later_twice = format!("{R11_CASES}/{LATER_TWICE}");
    assert!(!corpus.contains(&later_twice));
}

#[test]
fn every_program_of_the_corpus_gives_what_its_fixture_says_as_shipped() {
    let corpus = corpus();
    let problems: Vec<String> = corpus
        .iter()
        .filter_map(|program| NO_NEW_NAMES.apply(|| baseline_problem(program)))
        .collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let stated = corpus
        .iter()
        .filter(|program| !matches!(program.expected, Expected::Unstated))
        .count();
    assert!(
        stated * 10 > corpus.len() * 9,
        "{stated} of {}",
        corpus.len()
    );
}

#[test]
fn every_run_gets_fresh_files() {
    let program = Program {
        name: "fresh.papx".to_string(),
        file: "fresh.papx".to_string(),
        source: Source::Strict(
            "function main(fs: Fs, out_0: Stdout) -> Result[Unit, IoError] {\n    print(out_0, read_file(fs, \"note.txt\")?);\n    return write_file(fs, \"note.txt\", \"changed\");\n}\n"
                .to_string(),
        ),
        setup: Setup {
            files: vec![("note.txt".to_string(), "given".to_string())],
            ..Setup::default()
        },
        expected: Expected::Unstated,
    };
    for _ in 0..2 {
        let found = ran(&program);
        assert_eq!(
            (found.status, stdout_of(&found).as_str()),
            (0, "given\n"),
            "{}",
            text(&found.stderr)
        );
    }
}

#[test]
fn new_names_keep_long_lists_calls_and_kinds_unchanged() {
    let inputs = boundary_programs().map(|path| Case::load(&path));
    let programs = english_programs(&inputs);
    assert_eq!(programs.len(), 2 * inputs.len());
    for program in &programs {
        if let Some(problem) = NO_NEW_NAMES.apply(|| baseline_problem(program)) {
            panic!("{problem}");
        }
    }
    let changed = differences(&programs, &NEW_NAMES);
    assert!(changed.is_empty(), "{}", report(&changed));
}

#[test]
fn a_new_built_in_and_a_new_synonym_change_no_program_of_the_corpus() {
    let differences = differences(&corpus(), &NEW_NAMES);
    assert!(differences.is_empty(), "{}", report(&differences));
}

#[test]
fn a_synonym_whose_words_a_corpus_program_defines_fails_the_check_at_that_sentence() {
    let differences = differences(&corpus(), &A_NAME_THE_CORPUS_DEFINES);
    let program = format!("{ENGLISH_CASES}/{GREETS}");
    assert!(
        differences
            .iter()
            .any(|difference| difference.program == program
                && difference.part == "strict code"
                && difference.sentence.as_deref() == Some(GREETING_SENTENCE)),
        "{}",
        report(&differences)
    );
}

#[test]
fn the_check_compares_the_say_back_and_the_run_as_well_as_the_strict_code() {
    let differences = differences(&[strict_case(LATER_TWICE)], &NEW_NAMES);
    let parts: Vec<&str> = differences
        .iter()
        .map(|difference| difference.part)
        .collect();
    assert_eq!(parts, ["say-back", "say-back read back", "pappaya run"]);
}

#[test]
fn an_own_function_beats_a_later_built_in_of_its_name_in_strict_code() {
    let program = strict_case(OWN_TWICE);
    for extras in [&NO_NEW_NAMES, &NEW_NAMES] {
        let ran = extras.apply(|| ran(&program));
        assert_eq!((ran.status, stdout_of(&ran).as_str()), (0, "4\n"));
    }
}

#[test]
fn a_program_that_defines_no_twice_gets_the_later_built_in_only_while_a_test_adds_it() {
    let program = strict_case(LATER_TWICE);
    let ran_with = NEW_NAMES.apply(|| ran(&program));
    assert_eq!((ran_with.status, stdout_of(&ran_with).as_str()), (0, "6\n"));
    assert_eq!(check_codes(&program), ["E0102"]);
    assert_eq!(ran(&program).status, EXIT_REJECTED);
}

#[test]
fn the_conformance_case_with_no_twice_passes_its_test_expectation_with_the_test_built_in() {
    let case = repo_root().join(R11_CASES).join(LATER_TWICE);
    let source = read(&case);
    let with_twice = parse_expectation(LATER_TWICE_WITH_THE_TEST_BUILT_IN).expect("a header");
    assert_eq!(
        with_later_builtins(&[TWICE], || run_case(&source, &with_twice)),
        Ok(())
    );
    assert!(run_case(&source, &with_twice).is_err());
    let shipped = header_of(&case);
    assert_eq!(run_case(&source, &shipped), Ok(()));
    assert!(with_later_builtins(&[TWICE], || run_case(&source, &shipped)).is_err());
}

#[test]
fn an_own_procedure_beats_a_later_built_in_of_its_name_in_english() {
    let program = english_text("own-twice.pap", OWN_QUOTED_TWICE);
    let without = NO_NEW_NAMES.apply(|| seen(&program));
    let with = NEW_NAMES.apply(|| seen(&program));
    assert_eq!(with, without);
    assert_eq!(
        (with.ran.status, stdout_of(&with.ran).as_str()),
        (0, "4\n"),
        "{:?}",
        with.strict
    );
}

#[test]
fn english_reaches_a_later_built_in_through_the_same_lookup_as_the_built_ins() {
    let program = english_text("later-twice.pap", SAYS_QUOTED_TWICE);
    let with = NEW_NAMES.apply(|| seen(&program));
    assert_eq!(with.strict, Ok(STRICT_LATER_TWICE.to_string()));
    assert_eq!((with.ran.status, stdout_of(&with.ran).as_str()), (0, "6\n"));
    assert!(refusal_code(&program).is_some());
}

#[test]
fn a_later_built_in_is_callable_but_not_reserved() {
    let twice = with_later_builtins(&[TWICE], || {
        (
            pappaya_check::callable_builtin("twice"),
            pappaya_check::is_reserved_builtin("twice"),
        )
    });
    let callable = twice.0.expect("twice is callable while a test adds it");
    assert_eq!(
        (
            callable.name,
            callable.params.len(),
            callable.reserved,
            twice.1
        ),
        ("twice", 1, false, false)
    );
    let trim = pappaya_check::callable_builtin("trim").expect("trim ships");
    assert!(trim.reserved && pappaya_check::is_reserved_builtin("trim"));
    assert_eq!(pappaya_check::callable_builtin("twice"), None);
}

#[test]
fn the_built_ins_of_today_stay_reserved_with_new_names_added() {
    let len = strict_case(RESERVED_LEN);
    let trim = english_case(RESERVED_TRIM);
    let to_lower = english_case(RESERVED_TO_LOWER);
    for extras in [&NO_NEW_NAMES, &NEW_NAMES] {
        assert_eq!(extras.apply(|| check_codes(&len)), ["E0113"]);
        assert_eq!(extras.apply(|| refusal_code(&trim)), Some("G0006"));
        assert_eq!(extras.apply(|| refusal_code(&to_lower)), Some("G0003"));
    }
}

#[test]
fn a_test_synonym_reads_as_its_built_in_only_while_a_test_adds_it() {
    let program = english_text("lowercase.pap", SAYS_LOWERCASE);
    let with = NEW_NAMES.apply(|| seen(&program));
    assert_eq!(
        with.strict,
        Ok("function main(out_0: Stdout) {\n    print(out_0, to_lower(\"ABC\"));\n}\n".to_string())
    );
    assert_eq!(
        (with.ran.status, stdout_of(&with.ran).as_str()),
        (0, "abc\n")
    );
    assert!(refusal_code(&program).is_some());
}

#[test]
fn a_procedure_the_program_defines_wins_over_a_synonym_of_its_name() {
    let program = english_case(GREETS);
    let without = strict_of(&program.source);
    let names_win = with_synonyms(&[GREET], Readings::ProgramNamesWin, || {
        strict_of(&program.source)
    });
    assert_eq!(names_win, without);
    let all_kept = with_synonyms(&[GREET], Readings::AllKept, || strict_of(&program.source));
    let refused = all_kept.expect_err("both readings are kept");
    assert_eq!(
        (refused.code, refused.sentence.as_str()),
        ("G0002", GREETING_SENTENCE)
    );
}

#[test]
fn a_synonym_over_a_longer_split_never_competes_with_a_reading_through_program_names() {
    let program = english_text("greets-the-trimmed.pap", GREETS_THE_TRIMMED);
    let without = NO_NEW_NAMES.apply(|| seen(&program));
    assert_eq!(
        (without.ran.status, stdout_of(&without.ran).as_str()),
        (0, "Hello, Bo\n"),
        "{:?}",
        without.strict
    );
    let names_win = with_synonyms(&[GREET_THE_TRIMMED], Readings::ProgramNamesWin, || {
        seen(&program)
    });
    assert_eq!(names_win, without);
    let differences = differences(&[program], &A_LONGER_SPLIT);
    assert!(
        differences
            .iter()
            .any(|difference| difference.part == "strict code"
                && difference.program == "greets-the-trimmed.pap"
                && difference.sentence.as_deref() == Some(GREETING_THE_TRIMMED)
                && difference.after.contains("G0002")),
        "{}",
        report(&differences)
    );
}

#[test]
fn a_synonym_over_a_longer_split_never_competes_with_program_names_in_a_case() {
    let program = english_text(
        "greets-the-trimmed-in-cases.pap",
        GREETS_THE_TRIMMED_IN_CASES,
    );
    let without = NO_NEW_NAMES.apply(|| seen(&program));
    assert_eq!(
        (without.ran.status, stdout_of(&without.ran).as_str()),
        (0, "Hello, Bo\n"),
        "{:?}",
        without.strict
    );
    let names_win = with_synonyms(&[GREET_THE_TRIMMED], Readings::ProgramNamesWin, || {
        seen(&program)
    });
    assert_eq!(names_win, without);
    let all_kept = with_synonyms(&[GREET_THE_TRIMMED], Readings::AllKept, || {
        strict_of(&program.source)
    });
    let refused = all_kept.expect_err("every reading is kept");
    assert_eq!(
        (refused.code, refused.sentence.as_str()),
        ("G0002", CASE_GREETING_THE_TRIMMED)
    );
    let otherwise_only = GREETS_THE_TRIMMED_IN_CASES.replace(
        &format!("{CASE_GREETING_THE_TRIMMED}\n2. "),
        "1. If it is 2, say \"two\".\n2. ",
    );
    let otherwise = english_text("greets-the-trimmed-otherwise.pap", &otherwise_only);
    let names_win = with_synonyms(&[GREET_THE_TRIMMED], Readings::ProgramNamesWin, || {
        seen(&otherwise)
    });
    assert_eq!(names_win, NO_NEW_NAMES.apply(|| seen(&otherwise)));
    assert_eq!(stdout_of(&names_win.ran), "Hello, Bo\n");
    let refused = with_synonyms(&[GREET_THE_TRIMMED], Readings::AllKept, || {
        strict_of(&otherwise.source)
    })
    .expect_err("every reading is kept");
    assert_eq!(
        (refused.code, refused.sentence.as_str()),
        ("G0002", OTHERWISE_GREETING_THE_TRIMMED)
    );
}

#[test]
fn two_synonyms_spelt_alike_are_both_kept_and_refused_as_two_meanings() {
    let program = english_text("lowercase.pap", SAYS_LOWERCASE);
    let one = with_synonyms(&[LOWERCASE_AS_TRIM], Readings::ProgramNamesWin, || {
        strict_of(&program.source)
    });
    assert!(one.is_ok(), "{one:?}");
    for readings in [Readings::ProgramNamesWin, Readings::AllKept] {
        let both = with_synonyms(&[LOWERCASE, LOWERCASE_AS_TRIM], readings, || {
            strict_of(&program.source)
        });
        let refused = both.expect_err("two synonyms give two meanings");
        assert_eq!(
            (refused.code, refused.sentence.as_str()),
            ("G0002", LOWERCASE_SENTENCE)
        );
    }
    let own = english_text("own-lowercase.pap", OWN_LOWERCASE);
    let differences = differences(&[own], &TWO_SYNONYMS_SPELT_ALIKE);
    assert!(
        differences
            .iter()
            .any(|difference| difference.part == "strict code"
                && difference.program == "own-lowercase.pap"
                && difference.sentence.as_deref() == Some(LOWERCASE_SENTENCE)
                && difference.after.contains("G0002")),
        "{}",
        report(&differences)
    );
}

#[test]
fn names_added_for_one_test_are_gone_when_it_ends() {
    let program = strict_case(LATER_TWICE);
    let inside = NEW_NAMES.apply(|| check_codes(&program));
    assert!(inside.is_empty(), "{inside:?}");
    assert_eq!(check_codes(&program), ["E0102"]);
    let english = english_text("lowercase.pap", SAYS_LOWERCASE);
    assert!(refusal_code(&english).is_some());
}

fn features_in_a_build(edges: &str) -> Vec<String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(cargo)
        .args([
            "tree",
            "--offline",
            "--locked",
            "--workspace",
            "--edges",
            edges,
            "--format",
            "{p} [{f}]",
            "--prefix",
            "none",
        ])
        .current_dir(repo_root())
        .output()
        .expect("cargo tree runs");
    assert!(
        output.status.success(),
        "cargo tree failed: {}",
        text(&output.stderr)
    );
    text(&output.stdout)
        .lines()
        .filter(|line| {
            CRATES_WITH_TEST_NAMES
                .iter()
                .any(|name| line.starts_with(&format!("{name} ")))
        })
        .map(String::from)
        .collect()
}

#[test]
fn only_a_test_build_can_add_built_ins_or_synonyms() {
    let normal = features_in_a_build("normal");
    let with_tests = features_in_a_build("normal,dev");
    for name in CRATES_WITH_TEST_NAMES {
        assert!(
            normal.iter().any(|line| line.starts_with(name)),
            "{normal:?}"
        );
        assert!(
            with_tests
                .iter()
                .any(|line| line.starts_with(name) && line.contains(TEST_NAMES_FEATURE)),
            "{with_tests:?}"
        );
    }
    assert!(
        normal.iter().all(|line| !line.contains(TEST_NAMES_FEATURE)),
        "a normal build turns on `{TEST_NAMES_FEATURE}`: {normal:?}"
    );
}

const READS_ITS_FIXTURE: &str = "Read the file \"in.txt\" and call it the text.\nSay the text.\n";

#[test]
fn a_guide_program_shown_with_explain_keeps_the_file_it_is_given() {
    let page = format!(
        "```pap\n{READS_ITS_FIXTURE}```\n```command\npappaya explain example.pap\n```\n```file in.txt\nfrom the fixture\n```\n```stdout\n{READS_ITS_FIXTURE}```\n```status\n0\n```\n"
    );
    let found = examples("docs/guide/99-probe.md", &page).expect("an English page");
    let program = guide_program(&found[0]);
    assert!(matches!(program.expected, Expected::Unstated));
    assert_eq!(
        program.setup.files,
        [("in.txt".to_string(), "from the fixture\n".to_string())]
    );
    let run = ran(&program);
    assert_eq!(run.status, 0, "{run:?}");
    assert!(run.stdout.starts_with(b"from the fixture\n"), "{run:?}");
}

#[test]
fn an_english_guide_page_enters_the_corpus_as_english_and_keeps_its_meaning() {
    let sum = read(&repo_root().join("crates/pappaya-cli/tests/chapter-one/sum.pap"));
    let page = format!("```pap\n{sum}```\n```stdout\n55\n```\n```status\n0\n```\n");
    let found = examples("docs/guide/99-probe.md", &page).expect("an English page");
    let program = guide_program(&found[0]);
    assert!(matches!(program.source, Source::English(_)));
    assert_eq!(program.file, ENGLISH_FILE);
    assert_eq!(baseline_problem(&program), None);
    let differences = differences(&[program], &NEW_NAMES);
    assert!(differences.is_empty(), "{}", report(&differences));
}
