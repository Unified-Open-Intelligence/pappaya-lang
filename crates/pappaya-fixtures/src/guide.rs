use std::collections::BTreeMap;
use std::fs;
use std::ops::Range;
use std::path::Path;

use pappaya_english::SourceFile;
use pappaya_syntax::lexer::{Tok, lex};
use pappaya_syntax::render;
use pulldown_cmark::{CodeBlockKind, Event as Mark, Options, Parser, Tag, TagEnd};
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

use crate::clutter::is_local_clutter;
use crate::comments::comment_lines;
use pappaya_diag::default_ignorable;

pub const PROGRAM_FILE: &str = "example.papx";
pub const ENGLISH_FILE: &str = "example.pap";
pub const GUIDE: &str = "docs/guide";
pub const README: &str = "README.md";
pub const PAGE_ENDING: &str = ".md";

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum Language {
    #[default]
    Strict,
    English,
}

impl Language {
    pub fn file(self) -> &'static str {
        match self {
            Language::Strict => PROGRAM_FILE,
            Language::English => ENGLISH_FILE,
        }
    }

    pub fn block(self) -> &'static str {
        match self {
            Language::Strict => "papx",
            Language::English => "pap",
        }
    }
}

pub const UNEXPECTED_ENTRY: &str = "is not a guide page: the guide folder holds only README.md and its pages, each a plain file whose name ends in .md, so GitHub shows no page the test skips";
pub fn expected_entry(name: &str) -> bool {
    name == README || (name.len() > PAGE_ENDING.len() && name.ends_with(PAGE_ENDING))
}

pub fn pages_in(folder: &Path, ignore_case: bool) -> Result<Vec<(String, String)>, String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder).map_err(|e| format!("{GUIDE}: {e}"))? {
        let entry = entry.map_err(|e| format!("{GUIDE}: {e}"))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let plain = entry.file_type().is_ok_and(|kind| kind.is_file());
        if plain && is_local_clutter(&name, ignore_case) {
            continue;
        }
        if !plain || !expected_entry(&name) {
            return Err(format!("{GUIDE}/{name} {UNEXPECTED_ENTRY}"));
        }
        names.push(name);
    }
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let page = format!("{GUIDE}/{name}");
            fs::read_to_string(folder.join(&name))
                .map(|markdown| (page.clone(), markdown))
                .map_err(|e| format!("{page}: {e}"))
        })
        .collect()
}

pub fn examples_in(folder: &Path, ignore_case: bool) -> Result<Vec<Example>, String> {
    let mut found = Vec::new();
    for (page, markdown) in pages_in(folder, ignore_case)? {
        if page != format!("{GUIDE}/{README}") {
            found.extend(examples(&page, &markdown)?);
        }
    }
    Ok(found)
}

pub const INDENTED: &str = "an indented line is a code block the test cannot run, in a quote or a list too; use a ``` block";
pub const NESTED: &str = "a code block must open with ``` at the start of the line, not in a quote, a list or a ~~~ fence";
pub const HTML: &str = "raw HTML cannot be checked: it may hold code the test does not run; use Markdown, and a ``` block for code";
pub const FOOTNOTE: &str = "a footnote cannot be checked: GitHub shows a code block inside one that the test would not run; write the text in the page";
pub const METADATA: &str = "a page cannot start with `---`: GitHub shows a front-matter block there as a table, not as code";
pub const BARE_CR: &str = "a carriage return not followed by a line feed ends a line on GitHub but not for the test's reader, so it could hide a block; end lines with LF or CRLF";
pub const NUL: &str = "a NUL character (U+0000) cannot be checked: GitHub shows it as U+FFFD, so the page would show a program other than the one the test runs";
pub const BYTE_ORDER_MARK: &str = "a byte order mark (U+FEFF) at the start of a page cannot be checked: GitHub skips it and shows the block after it, while the test's reader keeps it and sees no block; save the page without it";
pub const REFUSED_CHARACTER: &str = "a page may not hold an invisible, control or format character";
pub const LONE_MARK: &str = "a page may not hold a combining mark after white space, after a Markdown sign (`, *, _, ~, [, |, the > of a quote or an autolink, or the ) of a link) or at its start, which GitHub draws over nothing or over a sign it hides";
pub const REFERENCE: &str = "a character reference in prose may not stand for a combining mark or a character a page may not hold, which GitHub draws over the sign before it or not at all";
pub const BLANK_CHARACTERS: [char; 2] = ['\u{2800}', '\u{16fe4}'];
pub const MARKDOWN_SIGNS: [char; 8] = ['`', '*', '_', '~', '[', '|', '>', ')'];
pub const TRAILING_SPACE: &str = "a line may not end with white space, such as a space, a tab, U+00A0, U+2007 or U+3000, which a reader cannot see";

pub const MATH: &str = "math cannot be checked: GitHub may read text after a `$` as a formula and show code inside it as one; keep `$` in code spans and blocks";
pub const INEXACT: &str = "the first line of a fenced block must be ``` and its kind, written exactly, with no space before or after it and no entity or escape";

pub const GITHUB: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_FOOTNOTES)
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS)
    .union(Options::ENABLE_GFM)
    .union(Options::ENABLE_MATH);

pub fn markdown_events(markdown: &str) -> impl Iterator<Item = (Mark<'_>, Range<usize>)> {
    Parser::new_ext(markdown, GITHUB).into_offset_iter()
}

pub fn line_of(markdown: &str, offset: usize) -> usize {
    markdown[..offset].matches('\n').count() + 1
}

pub fn fence_problem(markdown: &str, range: &Range<usize>) -> Option<&'static str> {
    let at_line_start = range.start == 0 || markdown[..range.start].ends_with('\n');
    let source = &markdown[range.clone()];
    let opening = source.lines().next().unwrap_or_default();
    if !at_line_start || !opening.starts_with("```") || opening.starts_with("````") {
        return Some(NESTED);
    }
    let lines: Vec<&str> = source.trim_end_matches('\n').lines().collect();
    let last = lines.last().copied().unwrap_or_default().trim();
    let fence_like = last.len() >= 3 && last.chars().all(|c| c == '`');
    match (lines.len() >= 2 && fence_like, lines.last() == Some(&"```")) {
        (true, true) => None,
        (true, false) => Some("a code block must close with ``` alone at the start of the line"),
        (false, _) => Some("a code block never closes"),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub stdout_before: usize,
    pub stderr_before: usize,
    pub line: String,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Example {
    pub location: String,
    pub language: Language,
    pub program: String,
    pub stdin: Option<String>,
    pub trace: Vec<Answer>,
    pub args: Option<Vec<String>>,
    pub command: Option<Vec<String>>,
    pub files: Vec<(String, String)>,
    pub stdout: Option<String>,
    pub stderr: Option<String>,
    pub status: Option<i32>,
    pub afterwards: Vec<(String, String)>,
    pub english: Vec<(String, String)>,
    pub blocks: BTreeMap<String, String>,
}

pub fn set_once<T>(slot: &mut Option<T>, value: T, what: &str) -> Result<(), String> {
    match slot {
        Some(_) => Err(format!("gives {what} twice")),
        None => {
            *slot = Some(value);
            Ok(())
        }
    }
}

pub fn plain_file_name(
    name: &str,
    own: &str,
    same_slot: &[(String, String)],
    other_slot: &[(String, String)],
) -> Result<(), String> {
    let plain = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !name.starts_with('.');
    if !plain {
        Err(format!(
            "`{name}` is not a plain file name in the run's folder"
        ))
    } else if name.eq_ignore_ascii_case(own) {
        Err(format!(
            "`{name}` is the program's own file on a file system that ignores letter case"
        ))
    } else if same_slot
        .iter()
        .any(|(other, _)| other.eq_ignore_ascii_case(name))
    {
        Err(format!(
            "`{name}` is given twice, counting names that differ only in letter case"
        ))
    } else if let Some((other, _)) = other_slot
        .iter()
        .find(|(other, _)| other != name && other.eq_ignore_ascii_case(name))
    {
        Err(format!(
            "`{name}` and `{other}` differ only in letter case, and are one file on a file system that ignores it"
        ))
    } else {
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Program(Language),
    English(String),
    Stdin,
    Trace,
    Args,
    Command,
    File(String),
    Stdout,
    Stderr,
    FileAfter(String),
    Status,
}

#[derive(Debug)]
pub struct Fence {
    pub kind: Kind,
    pub no_newline: bool,
    pub text: String,
    pub line: usize,
}

impl Kind {
    pub fn label(&self) -> String {
        match self {
            Kind::Program(language) => language.block().to_string(),
            Kind::English(case) => format!("pap {case}"),
            Kind::Stdin => "stdin".to_string(),
            Kind::Trace => "trace".to_string(),
            Kind::Args => "args".to_string(),
            Kind::Command => "command".to_string(),
            Kind::File(name) => format!("file {name}"),
            Kind::Stdout => "stdout".to_string(),
            Kind::Stderr => "stderr".to_string(),
            Kind::FileAfter(name) => format!("file-after {name}"),
            Kind::Status => "status".to_string(),
        }
    }
}

pub const KINDS: &str = "the kinds are papx, pap, pap CASE, stdin, trace, args, command, file NAME, stdout, stderr, file-after NAME and status, and stdin, file, stdout, stderr and file-after may end with ` no-newline`";

pub fn kind_of(info: &str) -> Result<(Kind, bool), String> {
    let words: Vec<&str> = info.split(' ').collect();
    let (kind, rest) = match words.as_slice() {
        ["papx"] => (Kind::Program(Language::Strict), None),
        ["pap"] => (Kind::Program(Language::English), None),
        ["pap", case] if is_case_name(case) => (Kind::English(case.to_string()), None),
        ["trace"] => (Kind::Trace, None),
        ["args"] => (Kind::Args, None),
        ["command"] => (Kind::Command, None),
        ["status"] => (Kind::Status, None),
        ["stdin", rest @ ..] => (Kind::Stdin, Some(rest)),
        ["stdout", rest @ ..] => (Kind::Stdout, Some(rest)),
        ["stderr", rest @ ..] => (Kind::Stderr, Some(rest)),
        ["file", name, rest @ ..] if !name.is_empty() => (Kind::File(name.to_string()), Some(rest)),
        ["file-after", name, rest @ ..] if !name.is_empty() => {
            (Kind::FileAfter(name.to_string()), Some(rest))
        }
        _ => return Err(format!("```{info} is not a block the test knows; {KINDS}")),
    };
    match rest.unwrap_or_default() {
        [] => Ok((kind, false)),
        ["no-newline"] => Ok((kind, true)),
        _ => Err(format!("```{info} is not a block the test knows; {KINDS}")),
    }
}

pub fn refused_character(found: char) -> bool {
    let category = match found.general_category() {
        GeneralCategory::Control => !matches!(found, '\t' | '\n' | '\r'),
        GeneralCategory::Format
        | GeneralCategory::LineSeparator
        | GeneralCategory::ParagraphSeparator
        | GeneralCategory::PrivateUse
        | GeneralCategory::Surrogate
        | GeneralCategory::Unassigned => true,
        _ => false,
    };
    category || BLANK_CHARACTERS.contains(&found) || default_ignorable(found)
}

pub fn combining_mark(found: char) -> bool {
    matches!(
        found.general_category(),
        GeneralCategory::NonspacingMark | GeneralCategory::EnclosingMark
    )
}

pub fn character_problem(markdown: &str) -> Option<String> {
    let mut bare = true;
    for (at, found) in markdown.char_indices() {
        let reason = if refused_character(found) {
            REFUSED_CHARACTER
        } else if bare && combining_mark(found) {
            LONE_MARK
        } else {
            bare = found.is_whitespace() || MARKDOWN_SIGNS.contains(&found);
            continue;
        };
        return Some(format!(
            "line {}: {reason} (U+{:04X})",
            line_of(markdown, at),
            u32::from(found)
        ));
    }
    markdown
        .split('\n')
        .position(|line| line.trim_end_matches('\r').ends_with(char::is_whitespace))
        .map(|index| format!("line {}: {TRAILING_SPACE}", index + 1))
}

pub fn reference_problem(source: &str, text: &str) -> Option<String> {
    let decoded = |found: char| text.matches(found).count() > source.matches(found).count();
    text.chars()
        .find(|&found| (refused_character(found) || combining_mark(found)) && decoded(found))
        .map(|found| format!("{REFERENCE} (U+{:04X})", u32::from(found)))
}

pub fn bare_carriage_return(markdown: &str) -> Option<usize> {
    markdown
        .match_indices('\r')
        .map(|(at, _)| at)
        .find(|&at| !markdown[at + 1..].starts_with('\n'))
}

pub fn fences(markdown: &str) -> Result<Vec<Fence>, String> {
    let mut found = Vec::new();
    let mut depth = 0usize;
    let mut open: Option<Fence> = None;
    if let Some(at) = markdown.find('\0') {
        return Err(format!("line {}: {NUL}", line_of(markdown, at)));
    }
    if markdown.starts_with('\u{feff}') {
        return Err(format!("line 1: {BYTE_ORDER_MARK}"));
    }
    if let Some(at) = bare_carriage_return(markdown) {
        return Err(format!("line {}: {BARE_CR}", line_of(markdown, at)));
    }
    if let Some(problem) = character_problem(markdown) {
        return Err(problem);
    }
    if markdown.lines().next().map(str::trim_end) == Some("---") {
        return Err(format!("line 1: {METADATA}"));
    }
    for (event, range) in markdown_events(markdown) {
        let at = line_of(markdown, range.start);
        match event {
            Mark::Start(Tag::CodeBlock(CodeBlockKind::Indented)) => {
                return Err(format!("line {at}: {INDENTED}"));
            }
            Mark::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                if depth > 0 {
                    return Err(format!("line {at}: {NESTED}"));
                }
                if let Some(problem) = fence_problem(markdown, &range) {
                    return Err(format!("line {at}: {problem}"));
                }
                let opening = markdown[range.clone()].lines().next().unwrap_or_default();
                if opening != format!("```{info}") {
                    return Err(format!("line {at}: {INEXACT}"));
                }
                let (kind, no_newline) = kind_of(&info).map_err(|e| format!("line {at}: {e}"))?;
                open = Some(Fence {
                    kind,
                    no_newline,
                    text: String::new(),
                    line: at,
                });
                depth += 1;
            }
            Mark::Text(text) => match open.as_mut() {
                Some(fence) => fence.text.push_str(&text),
                None if text.contains('$') => return Err(format!("line {at}: {MATH}")),
                None => {
                    if let Some(problem) = reference_problem(&markdown[range.clone()], &text) {
                        return Err(format!("line {at}: {problem}"));
                    }
                }
            },
            Mark::Start(Tag::FootnoteDefinition(_)) | Mark::FootnoteReference(_) => {
                return Err(format!("line {at}: {FOOTNOTE}"));
            }
            Mark::InlineMath(_) | Mark::DisplayMath(_) => {
                return Err(format!("line {at}: {MATH}"));
            }
            Mark::End(TagEnd::CodeBlock) => {
                depth -= 1;
                found.extend(open.take());
            }
            Mark::Start(Tag::HtmlBlock) | Mark::Html(_) | Mark::InlineHtml(_) => {
                return Err(format!("line {at}: {HTML}"));
            }
            Mark::Start(_) => depth += 1,
            Mark::End(_) => depth -= 1,
            _ => {}
        }
    }
    Ok(found)
}

pub fn status_of(text: &str) -> Result<i32, String> {
    let digits = text.strip_suffix('\n').unwrap_or(text);
    let plain = !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && (digits.len() == 1 || !digits.starts_with('0'));
    match digits.parse::<u8>() {
        Ok(status) if plain => Ok(i32::from(status)),
        _ => Err(format!(
            "a ```status block holds one exit status from 0 to 255 on one line, not {text:?}"
        )),
    }
}

pub fn strict_command(words: &[&str]) -> bool {
    matches!(
        words,
        ["check", PROGRAM_FILE] | ["check", "--json", PROGRAM_FILE]
    )
}

pub fn english_command(words: &[&str]) -> bool {
    match words {
        ["check", ENGLISH_FILE]
        | ["check", "--json", ENGLISH_FILE]
        | ["run", ENGLISH_FILE]
        | ["explain", ENGLISH_FILE]
        | ["build", ENGLISH_FILE] => true,
        ["build", ENGLISH_FILE, "-o", name] => {
            plain_file_name(name, ENGLISH_FILE, &[], &[]).is_ok()
        }
        _ => false,
    }
}

pub fn command_of(text: &str, language: Language) -> Result<Vec<String>, String> {
    let line = text.strip_suffix('\n').unwrap_or(text);
    let words: Vec<&str> = line.split(' ').collect();
    let known = match (language, words.as_slice()) {
        (Language::Strict, ["pappaya", rest @ ..]) => strict_command(rest),
        (Language::English, ["pappaya", rest @ ..]) => english_command(rest),
        _ => false,
    };
    match (known, language) {
        (true, _) => Ok(words[1..].iter().map(|word| word.to_string()).collect()),
        (false, Language::Strict) => Err(format!(
            "a ```command block holds exactly `pappaya check {PROGRAM_FILE}` or `pappaya check --json {PROGRAM_FILE}`, not {text:?}"
        )),
        (false, Language::English) => Err(format!(
            "a ```command block on an English page holds exactly one of `pappaya check {ENGLISH_FILE}`, `pappaya check --json {ENGLISH_FILE}`, `pappaya run {ENGLISH_FILE}`, `pappaya explain {ENGLISH_FILE}`, `pappaya build {ENGLISH_FILE}` and `pappaya build {ENGLISH_FILE} -o NAME`, with NAME a plain file name, not {text:?}"
        )),
    }
}

pub fn command_is(example: &Example, verb: &str) -> bool {
    example
        .command
        .as_ref()
        .is_some_and(|words| words.first().is_some_and(|word| word == verb))
}

pub fn checks_only(example: &Example) -> bool {
    command_is(example, "check")
}

pub fn explains(example: &Example) -> bool {
    command_is(example, "explain")
}

pub fn shows_no_run(example: &Example) -> bool {
    checks_only(example) || explains(example)
}

fn trace(example: &mut Example, text: &str) -> Result<(), String> {
    if example.language != Language::English {
        return Err("a trace belongs to an English program".to_string());
    }
    let mut stdin = String::new();
    let mut stdout = String::new();
    let mut stderr = String::new();
    for line in text.lines() {
        let (stream, value) = line.split_once(' ').unwrap_or_default();
        let value = format!("{value}\n");
        match stream {
            "out" => stdout.push_str(&value),
            "err" => stderr.push_str(&value),
            "in" if stdout.is_empty() && stderr.is_empty() => {
                return Err("a trace must show the prompt before the first answer".to_string());
            }
            "in" => {
                stdin.push_str(&value);
                example.trace.push(Answer {
                    stdout_before: stdout.len(),
                    stderr_before: stderr.len(),
                    line: value,
                });
            }
            _ => {
                return Err(format!(
                    "expected out TEXT, err TEXT or in TEXT in the trace, got {line:?}"
                ));
            }
        }
    }
    if example.trace.is_empty() {
        return Err("a trace must give at least one answer".to_string());
    }
    set_once(&mut example.stdin, stdin, "standard input")?;
    set_once(&mut example.stdout, stdout, "standard output")?;
    set_once(&mut example.stderr, stderr, "standard error")
}

pub fn fill(example: &mut Example, fence: Fence) -> Result<(), String> {
    let text = match fence.no_newline {
        true => fence
            .text
            .strip_suffix('\n')
            .map(str::to_string)
            .unwrap_or(fence.text),
        false => fence.text,
    };
    match fence.kind {
        Kind::Program(_) => unreachable!("a program starts an example"),
        Kind::English(_) if example.language == Language::English => Err(
            "a ```pap CASE draft belongs under a strict program; an English page's program is its own English".to_string(),
        ),
        Kind::English(case) => {
            if !comment_lines(&text).is_empty() {
                return Err(
                    "draft English holds `//` or `/*`, and Pappaya has no comments".to_string(),
                );
            }
            example.english.push((case, text));
            Ok(())
        }
        Kind::Trace => trace(example, &text),
        Kind::Stdin => set_once(&mut example.stdin, text, "standard input"),
        Kind::Args => set_once(
            &mut example.args,
            text.lines().map(str::to_string).collect(),
            "arguments",
        ),
        Kind::Command => set_once(
            &mut example.command,
            command_of(&text, example.language)?,
            "a command",
        ),
        Kind::Stdout => set_once(&mut example.stdout, text, "standard output"),
        Kind::Stderr => set_once(&mut example.stderr, text, "standard error"),
        Kind::Status => set_once(&mut example.status, status_of(&text)?, "an exit status"),
        Kind::File(name) => {
            plain_file_name(
                &name,
                example.language.file(),
                &example.files,
                &example.afterwards,
            )?;
            example.files.push((name, text));
            Ok(())
        }
        Kind::FileAfter(name) => {
            plain_file_name(
                &name,
                example.language.file(),
                &example.afterwards,
                &example.files,
            )?;
            example.afterwards.push((name, text));
            Ok(())
        }
    }
}

pub fn examples(page: &str, markdown: &str) -> Result<Vec<Example>, String> {
    let mut found: Vec<Example> = Vec::new();
    for fence in fences(markdown).map_err(|e| format!("{page}: {e}"))? {
        let at = format!("{page}:{}", fence.line);
        if let Kind::Program(language) = fence.kind {
            found.push(program_example(&found, language, fence.text, at)?);
            continue;
        }
        let example = found
            .last_mut()
            .ok_or_else(|| format!("{at}: a block before any program"))?;
        if example.status.is_some() && !matches!(fence.kind, Kind::English(_)) {
            return Err(format!(
                "{at}: a block of the run after its ```status block; the status ends the run, and only ```pap CASE blocks may follow it"
            ));
        }
        example.blocks.insert(fence.kind.label(), at.clone());
        fill(example, fence).map_err(|e| format!("{at}: {e}"))?;
    }
    if let Some(example) = found
        .iter()
        .find(|example| shows_no_run(example) && example.args.is_some())
    {
        return Err(format!(
            "{}: a program given to `pappaya check` or `pappaya explain` takes no arguments",
            example.location
        ));
    }
    if let Some(example) = found
        .iter()
        .find(|example| shows_no_run(example) && example.stdin.is_some())
    {
        return Err(format!(
            "{}: a program given to `pappaya check` or `pappaya explain` reads no standard input",
            example.location
        ));
    }
    if let Some(example) = found
        .iter()
        .find(|e| !e.trace.is_empty() && e.status == Some(3))
    {
        return Err(format!(
            "{}: a refused program cannot have a trace",
            example.location
        ));
    }
    if let Some(problem) = found.iter().find_map(path_problem) {
        return Err(problem);
    }
    match found.iter().find(|example| example.status.is_none()) {
        Some(example) => Err(format!(
            "{}: the program has no ```status block",
            example.location
        )),
        None => Ok(found),
    }
}

pub const MIXED: &str = "a page holds programs of one kind: ```pap programs make an English page and ```papx programs a strict one, and this page has both";

pub fn program_example(
    found: &[Example],
    language: Language,
    program: String,
    at: String,
) -> Result<Example, String> {
    if found.iter().any(|example| example.language != language) {
        return Err(format!("{at}: {MIXED}"));
    }
    if !comment_lines(&program).is_empty() {
        return Err(format!(
            "{at}: a program holds `//` or `/*`, and Pappaya has no comments"
        ));
    }
    Ok(Example {
        location: at,
        language,
        program,
        ..Example::default()
    })
}

pub fn strict_code(example: &Example) -> Option<String> {
    match example.language {
        Language::Strict => Some(example.program.clone()),
        Language::English => {
            let files = [SourceFile {
                name: ENGLISH_FILE.to_string(),
                text: example.program.clone(),
            }];
            pappaya_english::read(&files)
                .ok()
                .map(|program| render(&program))
        }
    }
}

pub fn file_strings(code: &str) -> Option<Vec<String>> {
    let tokens = lex(code).unwrap_or_default();
    let has_files = tokens
        .iter()
        .any(|token| matches!(&token.tok, Tok::Ident(name) if name == "Fs"));
    has_files.then(|| {
        tokens
            .into_iter()
            .filter_map(|token| match token.tok {
                Tok::Str(text) => Some(text),
                _ => None,
            })
            .collect()
    })
}

pub fn path_problem(example: &Example) -> Option<String> {
    let code = strict_code(example)?;
    let mut strings = file_strings(&code)?.into_iter();
    if let Some(text) =
        strings.find(|text| text.contains(['/', '\\']) || text == "." || text == "..")
    {
        return Some(format!(
            "{}: a program with an `Fs` handle holds the string {text:?}, a path that could reach outside its folder",
            example.location
        ));
    }
    let given = example
        .args
        .iter()
        .flatten()
        .map(|arg| ("an argument", arg.clone()))
        .chain(
            example
                .stdin
                .iter()
                .map(|input| ("its input", input.clone())),
        )
        .chain(
            example
                .files
                .iter()
                .map(|(_, text)| ("a file it is given", text.clone())),
        );
    if code.contains('/') {
        return Some(format!(
            "{}: a program with an `Fs` handle holds `/` in its own text, and could reach outside its folder",
            example.location
        ));
    }
    for (place, text) in given {
        if text.contains(['/', '\\']) {
            return Some(format!(
                "{}: a program with an `Fs` handle holds `/` or `\\` in {place}, and could reach outside its folder",
                example.location
            ));
        }
        if text
            .split_whitespace()
            .any(|word| word == "." || word == "..")
        {
            return Some(format!(
                "{}: a program with an `Fs` handle names `.` or `..` in {place}, and could reach outside its folder",
                example.location
            ));
        }
    }
    None
}

pub fn is_case_name(span: &str) -> bool {
    span.starts_with('e')
        && span.contains('-')
        && span
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}
