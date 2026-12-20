mod bounded;
mod command;
mod fuzzing;
pub mod markdown;
mod root;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use pappaya_cli::commands::{EXIT_REJECTED, EXIT_SUITE_FAILED, EXIT_UNREADABLE, EXIT_USAGE};
use pappaya_cli::conformance::Workspace;
use pappaya_cli::fmt::{EXIT_FORMATTER_FAULT, EXIT_UNFORMATTED, EXIT_UNWRITABLE};
use pappaya_cli::internal_error::EXIT_INTERNAL_ERROR;
use pappaya_cli::output::EXIT_UNREPORTED;
use pappaya_interp::EXIT_ABORT;
use pappaya_rust::build::{BuildError, CACHE_VARIABLE, Named};
use pappaya_rust::map::MAP_HEADER;
use pappaya_syntax::{INDENT, WIDTH};
use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};
use regex::Regex;
use root::repo_root;

const BUILD_GUIDE: &str = "docs/guide/13-building-and-running.md";
const EXAMPLES_README: &str = "examples/README.md";
const TODAY: &str = "What runs today";
const TODAY_PROSE: [&str; 3] = [
    "Hello world, in `hello.pap`:",
    "`pappaya run` checks it and runs it on the interpreter:",
    "`pappaya build` checks it the same way and writes a native program, `hello`, which then runs:",
];
const CLI_README: &str = "crates/pappaya-cli/README.md";
const CLI_SOURCE_README: &str = "crates/pappaya-cli/src/README.md";
const DOCUMENTED_FOLDERS: [&str; 2] = ["crates", "editors"];
const QUOTES_WRONG_COMMANDS: &str = "crates/pappaya-cli/tests/README.md";
const NO_RUSTC: BuildError = BuildError::NoRustc(String::new());
const UNWRITABLE_BUILD: BuildError = BuildError::Files(String::new(), None);
const REFUSED_RUST: BuildError = BuildError::Rustc {
    stage: "",
    output: String::new(),
    source: String::new(),
    named: Named::InStrictCode(Vec::new()),
    saved: None,
};
const BUILT_IN_FLAGS: [&str; 2] = ["help", "version"];

fn read(path: &str) -> String {
    let doc_path = repo_root().join(path);
    fs::read_to_string(&doc_path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", doc_path.display()))
}

fn help(args: &[&str]) -> String {
    let out = command::pappaya()
        .args(args)
        .arg("--help")
        .output()
        .expect("pappaya runs");
    assert_eq!(out.status.code(), Some(0), "{args:?} --help");
    String::from_utf8(out.stdout).expect("help is UTF-8")
}

fn section<'h>(help: &'h str, heading: &str) -> impl Iterator<Item = &'h str> {
    help.lines()
        .skip_while(move |line| *line != heading)
        .skip(1)
        .take_while(|line| !line.is_empty())
}

fn commands() -> BTreeSet<String> {
    section(&help(&[]), "Commands:")
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_owned)
        .collect()
}

fn flags(command: &str) -> BTreeSet<String> {
    let flag = Regex::new(r"--([a-z][a-z-]*)").expect("a regex");
    section(&help(&[command]), "Options:")
        .flat_map(|line| flag.captures_iter(line).map(|found| found[1].to_owned()))
        .filter(|name| !BUILT_IN_FLAGS.contains(&name.as_str()))
        .collect()
}

fn readmes(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("folder listed") {
        let entry_path = entry.expect("directory entry").path();
        let name = entry_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        if entry_path.is_dir() && !name.starts_with('.') && name != "target" {
            readmes(&entry_path, found);
        } else if name == "README.md" {
            found.push(entry_path);
        }
    }
}

fn documents() -> Vec<(String, String)> {
    let quotes_wrong_commands = repo_root().join(QUOTES_WRONG_COMMANDS);
    let mut paths = vec![repo_root().join("README.md"), repo_root().join(BUILD_GUIDE)];
    for folder in DOCUMENTED_FOLDERS {
        readmes(&repo_root().join(folder), &mut paths);
    }
    paths
        .into_iter()
        .filter(|path| *path != quotes_wrong_commands)
        .map(|path| {
            let text = fs::read_to_string(&path).expect("readable document");
            (path.display().to_string(), text)
        })
        .collect()
}

#[test]
fn every_command_and_flag_the_docs_name_exists() {
    let built = commands();
    let mention = Regex::new(r"`pappaya ([a-z]+)([^`]*)`").expect("a regex");
    let flag = Regex::new(r"--([a-z][a-z-]*)").expect("a regex");
    let mut problems = Vec::new();
    for (path, text) in documents() {
        for found in mention.captures_iter(&text) {
            let command = &found[1];
            if found[0].trim_matches('`') == MAP_HEADER {
                continue;
            }
            if !built.contains(command) {
                problems.push(format!("{path}: `pappaya {command}` is not a command"));
                continue;
            }
            let known = flags(command);
            for named in flag.captures_iter(&found[2]) {
                if !known.contains(&named[1]) {
                    problems.push(format!(
                        "{path}: `pappaya {command}` has no `--{}`",
                        &named[1]
                    ));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn command_line_row() -> String {
    read(CLI_SOURCE_README)
        .lines()
        .find(|line| line.starts_with("| `main.rs` |"))
        .expect("the source README describes main.rs")
        .to_owned()
}

#[test]
fn the_source_readme_shows_every_command_and_each_of_its_flags() {
    let row = command_line_row();
    let usage = Regex::new(r"`([a-z]+)( [^`]*)?`").expect("a regex");
    for command in commands() {
        let shown: String = usage
            .captures_iter(&row)
            .filter(|found| found[1] == *command)
            .map(|found| found.get(2).map_or("", |rest| rest.as_str()).to_owned())
            .collect();
        assert!(!shown.is_empty(), "main.rs row does not show `{command}`");
        for flag in flags(&command) {
            assert!(
                shown.contains(&format!("--{flag}")),
                "main.rs row does not show `{command} --{flag}`"
            );
        }
    }
}

fn listed_codes(text: &str, opening: &str) -> BTreeMap<u8, String> {
    let line = text
        .lines()
        .find(|line| line.starts_with(opening))
        .unwrap_or_else(|| panic!("no line starts with {opening:?}"));
    let body = line[opening.len()..].trim_start();
    let starts: Vec<(usize, u8)> = Regex::new(r"(?:^|: |; )(\d+) ")
        .expect("a regex")
        .captures_iter(body)
        .map(|found| {
            let number = found.get(1).expect("a code");
            (
                number.start(),
                number.as_str().parse().expect("a small number"),
            )
        })
        .collect();
    starts
        .iter()
        .enumerate()
        .map(|(at, &(start, code))| {
            let end = starts.get(at + 1).map_or(body.len(), |&(next, _)| next);
            (code, body[start..end].to_lowercase())
        })
        .collect()
}

fn assert_meanings(file: &str, listed: &BTreeMap<u8, String>, wanted: &[(u8, &[&str])]) {
    let codes: BTreeSet<u8> = wanted.iter().map(|(code, _)| *code).collect();
    assert_eq!(
        listed.keys().copied().collect::<BTreeSet<u8>>(),
        codes,
        "{file}"
    );
    for (code, words) in wanted {
        let meaning = &listed[code];
        for word in *words {
            assert!(
                meaning.contains(word),
                "{file}: code {code} is {meaning:?}, which must say {word:?}"
            );
        }
    }
}

#[test]
fn the_exit_codes_in_the_docs_are_the_constants_with_their_meanings() {
    assert_meanings(
        CLI_README,
        &listed_codes(&read(CLI_README), "Exit codes:"),
        &[
            (0, &["success"]),
            (
                EXIT_SUITE_FAILED,
                &["`err`", "conformance", "`fmt --check`"],
            ),
            (EXIT_ABORT, &["aborted"]),
            (EXIT_REJECTED, &["diagnostics", "does not parse", "comment"]),
            (EXIT_USAGE, &["usage"]),
            (EXIT_UNREADABLE, &["read", "listed", "regular file"]),
            (NO_RUSTC.exit_status(), &["cannot run `rustc`"]),
            (EXIT_FORMATTER_FAULT, &["formatter bug", "compiler bug"]),
            (EXIT_INTERNAL_ERROR, &["internal error", "please report it"]),
            (EXIT_UNWRITABLE, &["`fmt` cannot write a file"]),
            (
                EXIT_UNREPORTED,
                &[
                    "cannot write its own report",
                    "standard output or standard error",
                    "writes nothing keeps its status",
                    "`run` keeps the program's own status",
                    "`--help` and `--version` text clap prints itself is unchanged",
                ],
            ),
            (UNWRITABLE_BUILD.exit_status(), &["`build` cannot write"]),
        ],
    );
    assert_eq!(EXIT_UNFORMATTED, EXIT_SUITE_FAILED);
    assert_eq!(REFUSED_RUST.exit_status(), EXIT_FORMATTER_FAULT);
    assert_eq!(UNWRITABLE_BUILD.exit_status(), EXIT_UNREPORTED);
    assert_meanings(
        BUILD_GUIDE,
        &listed_codes(&read(BUILD_GUIDE), "**Exit codes.**"),
        &[
            (0, &["done"]),
            (EXIT_UNFORMATTED, &["--check", "format"]),
            (EXIT_REJECTED, &["does not parse", "comment"]),
            (EXIT_USAGE, &[".papx"]),
            (EXIT_UNREADABLE, &["unreadable", "listed", "regular file"]),
            (EXIT_FORMATTER_FAULT, &["formatter bug"]),
            (EXIT_UNWRITABLE, &["unwritable", "folder"]),
            (
                EXIT_UNREPORTED,
                &["report", "standard output", "standard error"],
            ),
        ],
    );
    let source_readme = read(CLI_SOURCE_README);
    for (value, name) in [
        (EXIT_UNFORMATTED, "EXIT_UNFORMATTED"),
        (EXIT_UNWRITABLE, "EXIT_UNWRITABLE"),
        (EXIT_FORMATTER_FAULT, "EXIT_FORMATTER_FAULT"),
        (EXIT_UNREPORTED, "EXIT_UNREPORTED"),
    ] {
        assert!(
            source_readme.contains(&format!("{value} `{name}`")),
            "{CLI_SOURCE_README} must say {value} `{name}`"
        );
    }
}

#[test]
fn the_layout_numbers_in_the_design_are_the_formatters() {
    let guide = read(BUILD_GUIDE);
    for claim in [
        format!("**{INDENT} spaces, LF line ends"),
        format!("**Lines up to {WIDTH} columns.**"),
    ] {
        assert!(guide.contains(&claim), "{BUILD_GUIDE} must say {claim:?}");
    }
}

fn with_thousands(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[test]
fn the_fuzz_count_in_the_design_is_the_tests_default() {
    let guide = read(BUILD_GUIDE);
    for claim in [
        format!(
            "{} mutated programs on every `cargo test`",
            with_thousands(fuzzing::DEFAULT_CASES)
        ),
        format!(
            "Of the {} mutants, {} parse and are formatted, {} of them unlike any seed program",
            with_thousands(fuzzing::DEFAULT_CASES),
            with_thousands(fuzzing::FORMATTED_AT_DEFAULT),
            with_thousands(fuzzing::FORMATTED_UNLIKE_ANY_SEED)
        ),
    ] {
        assert!(guide.contains(&claim), "{BUILD_GUIDE} must say {claim:?}");
    }
}

#[test]
fn the_gate_command_the_design_proposes_does_what_the_design_says_today() {
    let guide = read(BUILD_GUIDE);
    let proposed = "pappaya fmt --check conformance examples spec/english-conformance";
    assert!(
        guide.contains(&format!(
            "`{proposed}`, exits 3 today: besides the diffs of the 122 programs it would change, it reports the 29 programs the parser must refuse"
        )),
        "the build guide must state what `{proposed}` does"
    );
    let args: Vec<&str> = proposed.split(' ').skip(1).collect();
    let out = command::pappaya()
        .current_dir(repo_root())
        .args(&args)
        .output()
        .expect("pappaya runs");
    assert_eq!(out.status.code(), Some(i32::from(EXIT_REJECTED)));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        stdout
            .lines()
            .filter(|line| line.starts_with("+++ "))
            .count(),
        122
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    let refused = stderr
        .lines()
        .filter(|line| line.contains(".papx:") && line.contains(": P0"))
        .count();
    assert_eq!(refused, 29, "{stderr}");
}

fn h2_section<'p>(page: &'p str, title: &str) -> &'p str {
    let mut headings = Vec::new();
    let mut open: Option<(usize, String)> = None;
    for (event, range) in Parser::new(page).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading {
                level: HeadingLevel::H2,
                ..
            }) => open = Some((range.start, String::new())),
            Event::Text(text) | Event::Code(text) => {
                if let Some((_, name)) = open.as_mut() {
                    name.push_str(&text);
                }
            }
            Event::End(TagEnd::Heading(HeadingLevel::H2)) => {
                if let Some((start, name)) = open.take() {
                    headings.push((start, range.end, name));
                }
            }
            _ => {}
        }
    }
    let named: Vec<usize> = (0..headings.len())
        .filter(|&at| headings[at].2 == title)
        .collect();
    assert_eq!(named.len(), 1, "the page has one section named {title}");
    let at = named[0];
    let end = headings.get(at + 1).map_or(page.len(), |next| next.0);
    &page[headings[at].1..end]
}

fn paragraphs(section: &str) -> Vec<&str> {
    Parser::new(section)
        .into_offset_iter()
        .filter(|(event, _)| matches!(event, Event::Start(Tag::Paragraph)))
        .map(|(_, range)| section[range].trim_end())
        .collect()
}

fn example(text: &str) -> (Vec<&str>, String) {
    let lines: Vec<&str> = text.lines().collect();
    let commands = lines
        .iter()
        .take_while(|line| line.starts_with("pappaya ") || line.starts_with("./"))
        .count();
    let output = lines[commands..]
        .iter()
        .map(|line| format!("{line}\n"))
        .collect();
    (lines[..commands].to_vec(), output)
}

fn documented(line: &str, folder: &Path, cache: &Path) -> String {
    let mut words = line.split(' ');
    let program = words.next().expect("a command");
    let mut command = if program == "pappaya" {
        let mut pappaya = command::pappaya();
        pappaya.env(CACHE_VARIABLE, cache);
        pappaya
    } else {
        command::colourless(Command::new(folder.join(program)))
    };
    command
        .current_dir(folder)
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = bounded::output(bounded::started(&mut command));
    assert_eq!(
        out.status.code(),
        Some(0),
        "{line}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("UTF-8 output")
}

#[test]
fn what_runs_today_on_the_overview_runs_and_builds_as_the_page_shows() {
    let page = read(EXAMPLES_README);
    assert_eq!(paragraphs(h2_section(&page, TODAY)), TODAY_PROSE);
    let blocks: Vec<markdown::CodeBlock> = markdown::parse(&page)
        .blocks
        .into_iter()
        .filter(|code| code.section == TODAY)
        .collect();
    assert!(
        blocks.iter().all(|code| code.closed),
        "every fence in {TODAY} closes"
    );
    let languages: Vec<&str> = blocks.iter().map(|code| code.block.lang.as_str()).collect();
    assert_eq!(languages, ["text", "bash", "bash"]);
    let run = example(&blocks[1].block.text);
    let build = example(&blocks[2].block.text);
    assert_eq!(run.0, ["pappaya run hello.pap"]);
    assert_eq!(build.0, ["pappaya build hello.pap", "./hello"]);
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let program = workspace.folder().join("program");
    let cache = workspace.folder().join("cache");
    fs::create_dir(&program).expect("a folder for hello.pap");
    fs::write(program.join("hello.pap"), &blocks[0].block.text).expect("hello.pap is written");
    let ran: String = run
        .0
        .iter()
        .map(|line| documented(line, &program, &cache))
        .collect();
    assert_eq!(ran, run.1, "pappaya run");
    assert!(
        !program.join("hello").exists(),
        "no program before pappaya build"
    );
    let built: String = build
        .0
        .iter()
        .map(|line| documented(line, &program, &cache))
        .collect();
    assert_eq!(built, build.1, "pappaya build, then the program");
    let folder = workspace.folder().to_path_buf();
    drop(workspace);
    assert!(!folder.exists(), "{} is removed", folder.display());
}

fn docs_to_code_table() -> String {
    let guide = read(BUILD_GUIDE);
    let start = guide
        .find("## Docs to code")
        .expect("the build guide has a docs-to-code table");
    let rest = &guide[start + 2..];
    let end = rest.find("\n## ").unwrap_or(rest.len());
    rest[..end].to_owned()
}

fn rust_text(dir: &Path, text: &mut String) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let entry_path = entry.path();
        if entry_path.is_dir() {
            rust_text(&entry_path, text);
        } else if entry_path.extension().is_some_and(|ext| ext == "rs") {
            text.push_str(&fs::read_to_string(&entry_path).expect("source"));
        }
    }
}

fn test_and_source_text() -> String {
    let mut text = String::new();
    for entry in fs::read_dir(repo_root().join("crates")).expect("crates") {
        let krate = entry.expect("a crate").path();
        for folder in ["src", "tests"] {
            rust_text(&krate.join(folder), &mut text);
        }
    }
    text
}

fn cited_files(path: &str) -> Vec<PathBuf> {
    let root = repo_root();
    let bases = ["", "crates", "crates/pappaya-cli", "crates/pappaya-syntax"];
    let mut found = Vec::new();
    for base in bases {
        let full = root.join(base).join(path);
        match path.rsplit_once("/*") {
            Some((folder, ending)) => {
                for entry in fs::read_dir(root.join(base).join(folder))
                    .into_iter()
                    .flatten()
                {
                    let file = entry.expect("an entry").path();
                    if file.to_string_lossy().ends_with(ending) && file.is_file() {
                        found.push(file);
                    }
                }
            }
            None if full.is_file() => found.push(full),
            None => {}
        }
    }
    found
}

fn defines_function(code: &str, name: &str) -> bool {
    match name.strip_suffix('*') {
        Some(prefix) => code.contains(&format!("fn {prefix}")),
        None => ["(", "<"]
            .iter()
            .any(|after| code.contains(&format!("fn {name}{after}"))),
    }
}

fn defines_type(code: &str, name: &str) -> bool {
    ["struct", "enum", "trait", "type"].iter().any(|kind| {
        Regex::new(&format!(r"\b{kind} {name}\b"))
            .unwrap()
            .is_match(code)
    })
}

fn is_command_line(cited: &str) -> bool {
    let mut words = cited.split(' ');
    let command = words.next().unwrap_or_default();
    commands().contains(command)
        && words.all(|word| {
            word.strip_prefix("--")
                .is_some_and(|flag| flags(command).contains(flag))
        })
}

fn is_file_name(cited: &str) -> bool {
    cited.contains('/')
        || [".rs", ".md", ".json"]
            .iter()
            .any(|end| cited.ends_with(end))
}

fn impl_blocks<'c>(code: &'c str, owner: &str) -> Vec<&'c str> {
    let opening = Regex::new(&format!(
        r"(?m)^impl(?:<[^>]*>)? (?:[\w:<>, ]+ for )?{owner}\b[^{{]*\{{"
    ))
    .unwrap();
    opening
        .find_iter(code)
        .map(|found| {
            let rest = &code[found.start()..];
            &rest[..rest.find("\n}\n").unwrap_or(rest.len())]
        })
        .collect()
}

fn files_text(cited: &str) -> String {
    cited_files(cited)
        .iter()
        .map(|file| fs::read_to_string(file).expect("a cited file"))
        .collect()
}

fn cited_item_exists(scope: &str, cited: &str) -> bool {
    let function = Regex::new(r"^[a-z_][a-z0-9_]*\*?$").unwrap();
    let type_name = Regex::new(r"^[A-Z][A-Za-z0-9]*$").unwrap();
    if let Some((owner, method)) = cited.split_once("::") {
        impl_blocks(scope, owner)
            .iter()
            .any(|block| defines_function(block, method))
    } else if type_name.is_match(cited) {
        defines_type(scope, cited)
    } else {
        function.is_match(cited) && defines_function(scope, cited) || is_command_line(cited)
    }
}

#[test]
fn every_file_and_item_the_docs_to_code_table_cites_exists() {
    let table = docs_to_code_table();
    let quoted = Regex::new(r"`([^`]+)`").unwrap();
    let code = test_and_source_text();
    let mut checked = 0;
    for row in table.lines().filter(|line| line.starts_with("| ")).skip(1) {
        let cells: Vec<&str> = row.trim_matches('|').split(" | ").collect();
        assert_eq!(
            cells.len(),
            4,
            "{BUILD_GUIDE}: a row that is not four cells: {row}"
        );
        for path in quoted
            .captures_iter(cells[1])
            .map(|found| found[1].to_owned())
        {
            if is_file_name(&path) {
                assert!(
                    !cited_files(&path).is_empty(),
                    "{BUILD_GUIDE} cites {path}, which is not there"
                );
            }
        }
        for cell in &cells[2..] {
            let mut scope = code.clone();
            for cited in quoted.captures_iter(cell).map(|found| found[1].to_owned()) {
                if is_file_name(&cited) {
                    assert!(
                        !cited_files(&cited).is_empty(),
                        "{BUILD_GUIDE} cites {cited}, which is not there"
                    );
                    scope = files_text(&cited);
                } else {
                    assert!(
                        cited_item_exists(&scope, &cited),
                        "{BUILD_GUIDE} cites {cited}, which is not in the file it is cited beside"
                    );
                }
                checked += 1;
            }
        }
    }
    assert!(checked >= 40, "only {checked} citations were checked");
}
