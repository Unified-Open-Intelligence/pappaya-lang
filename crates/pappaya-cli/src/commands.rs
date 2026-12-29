use std::cell::Cell;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use pappaya_check::check;
use pappaya_check::resolved::Program;
use pappaya_diag::{Diagnostic, to_json};
use pappaya_english::{ENGLISH_EXTENSION, SourceFile, Where, say_back};
use pappaya_interp::{Abort, EXIT_ABORT, Halt, Host, SystemHost, run_program, standard_error};
use pappaya_rust::build::{Binary, BuildError, Request, Rustc, build};
use pappaya_rust::{RustProgram, lower};
use pappaya_syntax::{STRICT_EXTENSION, ast, parse};

use crate::colour::Colour;
use crate::diagnostics::{self, Form, Object, Recorded, Stage, named, stopped};
use crate::english;
use crate::output::{
    EXIT_UNREPORTED, exit_once_written, print_stderr, print_stdout, status_once_written,
    write_stdout,
};
use crate::places::claim;
use crate::report::{excerpt, on_one_line, painted_block, painted_blocks, shown, shown_path};

pub const EXIT_REJECTED: u8 = 3;
pub const EXIT_SUITE_FAILED: u8 = 1;
pub use pappaya_interp::EXIT_SUCCESS;
pub const EXIT_USAGE: u8 = 64;
pub const EXIT_UNREADABLE: u8 = 66;

#[derive(Debug)]
pub enum Diagnosis {
    Unparsed(Diagnostic),
    Rejected(Vec<Diagnostic>),
    Accepted(Program),
}

impl Diagnosis {
    pub fn diagnostics(&self) -> &[Diagnostic] {
        match self {
            Diagnosis::Unparsed(syntax_error) => std::slice::from_ref(syntax_error),
            Diagnosis::Rejected(diagnostics) => diagnostics,
            Diagnosis::Accepted(_) => &[],
        }
    }

    pub fn objects(&self, file: &Path) -> Vec<Object> {
        let stage = match self {
            Diagnosis::Unparsed(_) => Stage::Parse,
            Diagnosis::Rejected(_) | Diagnosis::Accepted(_) => Stage::Check,
        };
        let name = named(file);
        self.diagnostics()
            .iter()
            .map(|diagnostic| Object::strict(stage, &name, diagnostic))
            .collect()
    }
}

pub fn diagnose(source: &str) -> Diagnosis {
    match parse(source) {
        Err(syntax_error) => Diagnosis::Unparsed(syntax_error),
        Ok(program) => match check(&program) {
            Ok(resolved) => Diagnosis::Accepted(resolved),
            Err(diagnostics) => Diagnosis::Rejected(diagnostics),
        },
    }
}

fn not_a_pappaya_file() -> String {
    format!(
        "Pappaya files end in `.{STRICT_EXTENSION}` (strict) or `.{ENGLISH_EXTENSION}` (exact English)"
    )
}

fn load(file: &Path, form: Form) -> Result<String, ExitCode> {
    if let Err(error) = fs::metadata(file) {
        return Err(cannot_read(file, &error, form));
    }
    if file.extension().and_then(|ext| ext.to_str()) != Some(STRICT_EXTENSION) {
        return Err(stopped(
            form,
            &format!("pappaya: {}: {}", shown_path(file), not_a_pappaya_file()),
            Object::new(Stage::Usage, not_a_pappaya_file()).in_file(named(file)),
            EXIT_USAGE,
        ));
    }
    fs::read_to_string(file).map_err(|error| cannot_read(file, &error, form))
}

fn cannot_read(file: &Path, error: &io::Error, form: Form) -> ExitCode {
    stopped(
        form,
        &format!(
            "pappaya: cannot read {}: {}",
            shown_path(file),
            shown(&error.to_string())
        ),
        Object::new(Stage::Usage, format!("cannot read the file: {error}")).in_file(named(file)),
        EXIT_UNREADABLE,
    )
}

fn report(
    file: &Path,
    source: &str,
    diagnostics: &[Diagnostic],
    print: fn(&str) -> io::Result<()>,
) -> io::Result<()> {
    for block in painted_blocks(file, source, diagnostics, Colour::for_stderr()) {
        print(&format!("{block}\n"))?;
    }
    Ok(())
}

pub fn check_command(file: &Path, json: bool, form: Form) -> ExitCode {
    if english::is_english(file) {
        return match english::load(file, form) {
            Ok(files) => english::check_command(&files, json, form, &pappaya_check::check),
            Err(exit) => exit,
        };
    }
    let source = match load(file, form) {
        Ok(source) => source,
        Err(exit) => return exit,
    };
    let diagnosis = diagnose(&source);
    let diagnostics = diagnosis.diagnostics();
    let status = if diagnostics.is_empty() {
        EXIT_SUCCESS
    } else {
        EXIT_REJECTED
    };
    if form == Form::Json {
        return diagnostics::reported(diagnosis.objects(file), status);
    }
    let written = if json {
        print_stdout(&to_json(diagnostics))
    } else {
        report(file, &source, diagnostics, print_stderr)
    };
    exit_once_written(written, status)
}

pub(crate) struct Explanation {
    pub reading: Reading,
    pub inputs: Vec<pappaya_check::resolved::Input>,
}

pub(crate) enum Reading {
    Single(String),
    Folder(Vec<pappaya_english::SaidFile>),
}

impl Explanation {
    pub(crate) fn text(self) -> String {
        self.reading.text()
    }
}

impl Reading {
    fn text(self) -> String {
        match self {
            Self::Single(text) => text,
            Self::Folder(files) => english::file_by_file(&files),
        }
    }

    fn parts(self, path: &Path) -> Vec<(String, String, String)> {
        match self {
            Self::Single(text) => vec![("main.pap".into(), shown_path(path), text)],
            Self::Folder(files) => files
                .into_iter()
                .map(|file| {
                    let label = english::file_label(&path.join(&file.name).to_string_lossy());
                    (file.name, label, said_lines(&file.lines))
                })
                .collect(),
        }
    }
}

fn compared(before: &Path, first: Reading, after: &Path, second: Reading) -> String {
    let mut pairs = std::collections::BTreeMap::new();
    for (name, label, text) in first.parts(before) {
        pairs.insert(
            (name != "main.pap", name),
            ((label, text), Default::default()),
        );
    }
    for (name, label, text) in second.parts(after) {
        pairs.entry((name != "main.pap", name)).or_default().1 = (label, text);
    }
    pairs
        .into_values()
        .map(|((before, old), (after, new))| crate::diff::changes(&before, &old, &after, &new))
        .collect()
}

fn reach_line(inputs: &[pappaya_check::resolved::Input]) -> String {
    use pappaya_check::resolved::{Handle, Input};
    let items = inputs
        .iter()
        .map(|input| match input {
            Input::Arguments => "command arguments",
            Input::Handle(Handle::Stdin) => "standard input",
            Input::Handle(Handle::Stdout) => "standard output",
            Input::Handle(Handle::Stderr) => "error output",
            Input::Handle(Handle::Fs) => "files",
        })
        .collect::<Vec<_>>();
    if items.is_empty() {
        "This program asks for no outside access.".to_owned()
    } else {
        format!("This program can use {}.", items.join(", "))
    }
}

pub fn explain_command(file: &Path) -> ExitCode {
    if let Some(code) = crate::code_help::requested(file)
        && matches!(file.symlink_metadata(), Err(error) if error.kind() == io::ErrorKind::NotFound)
    {
        return match crate::code_help::explanation(code) {
            Some(message) => exit_once_written(print_stdout(&message), EXIT_SUCCESS),
            None => exit_once_written(
                print_stderr(&format!("pappaya: unknown diagnostic code {code}")),
                EXIT_USAGE,
            ),
        };
    }
    if english::is_english(file) {
        return english::explain_command(file, &pappaya_check::check);
    }
    said(strict_explanation(file).map(Explanation::text))
}

pub fn explain_reach_command(file: &Path) -> ExitCode {
    said(explanation(file).map(|explained| {
        let access = reach_line(&explained.inputs);
        format!("{}\nOutside access\n{access}\n", explained.text())
    }))
}

pub fn explain_diff_command(before: &Path, after: &Path) -> ExitCode {
    said(explanation(before).and_then(|first| {
        let second = explanation(after)?;
        Ok(compared(before, first.reading, after, second.reading))
    }))
}

pub(crate) fn said(text: Result<String, ExitCode>) -> ExitCode {
    match text {
        Ok(text) => exit_once_written(write_stdout(&text), EXIT_SUCCESS),
        Err(exit) => exit,
    }
}

fn explanation(file: &Path) -> Result<Explanation, ExitCode> {
    if english::is_english(file) {
        english::explanation(file, &pappaya_check::check)
    } else {
        strict_explanation(file)
    }
}

fn strict_explanation(file: &Path) -> Result<Explanation, ExitCode> {
    let source = load(file, Form::Text)?;
    let (program, checked) = checked_strict(&source).map_err(|diagnostics| {
        exit_once_written(
            report(file, &source, &diagnostics, print_stderr),
            EXIT_REJECTED,
        )
    })?;
    let text = verified_explanation(&program, said_lines(&say_back(&program))).map_err(|reason| {
        exit_once_written(
            print_stderr(&format!(
                "pappaya: {} passed the strict check, but explain cannot say it back in English (E13.2): {reason}",
                shown_path(file)
            )),
            EXIT_REJECTED,
        )
    })?;
    Ok(Explanation {
        reading: Reading::Single(text),
        inputs: checked.inputs().to_vec(),
    })
}

fn checked_strict(source: &str) -> Result<(ast::Program, Program), Vec<Diagnostic>> {
    let program = parse(source).map_err(|syntax_error| vec![syntax_error])?;
    let checked = check(&program)?;
    Ok((program, checked))
}

fn verified_explanation(program: &ast::Program, text: String) -> Result<String, String> {
    let file = SourceFile {
        name: "generated English".into(),
        text,
    };
    let checked = pappaya_english::check(std::slice::from_ref(&file)).map_err(|refusal| {
        let line = match &refusal.at {
            Where::Sentence(place) => place.line,
            Where::Heading { line, .. } => *line,
        };
        format!(
            "{} ({}) on line {line} of the generated English: {}",
            refusal.code(),
            refusal.kind.rule(),
            shown(&refusal.message)
        )
    })?;
    if !checked.matches_strict(program) {
        return Err("the generated English reads back as a different strict program".into());
    }
    Ok(file.text)
}

pub fn said_lines(said: &[String]) -> String {
    said.iter().map(|line| format!("{line}\n")).collect()
}

pub fn run_command(file: &Path, arguments: &[OsString], form: Form) -> ExitCode {
    if english::is_english(file) {
        return match english::load(file, form) {
            Ok(files) => english::run_command(&files, arguments, form, &pappaya_check::check),
            Err(exit) => exit,
        };
    }
    let source = match load(file, form) {
        Ok(source) => source,
        Err(exit) => return exit,
    };
    let mut host = SystemHost::new(text_arguments(arguments));
    let status = match form {
        Form::Text => run_strict(file, &source, &mut host, &mut standard_error()),
        Form::Json => run_strict_lines(file, &source, &mut host, &mut standard_error()),
    };
    ExitCode::from(status)
}

pub fn text_arguments(arguments: &[OsString]) -> Vec<String> {
    arguments
        .iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect()
}

pub fn run_strict(file: &Path, source: &str, host: &mut dyn Host, errors: &mut dyn Write) -> u8 {
    let program = match diagnose(source) {
        Diagnosis::Accepted(program) => program,
        rejected => {
            let written =
                painted_blocks(file, source, rejected.diagnostics(), Colour::for_stderr())
                    .try_for_each(|block| writeln!(errors, "{block}\n"));
            return status_once_written(written, EXIT_REJECTED);
        }
    };
    let logical = PathBuf::from(logical_name(&file.to_string_lossy()));
    run_checked(&program, host, errors, &|abort| {
        painted_block(
            &logical,
            source,
            &abort.to_diagnostic(),
            Colour::for_stderr(),
        )
    })
}

pub fn run_strict_lines(
    file: &Path,
    source: &str,
    host: &mut dyn Host,
    errors: &mut dyn Write,
) -> u8 {
    let program = match diagnose(source) {
        Diagnosis::Accepted(program) => program,
        rejected => {
            let written = diagnostics::write_all(errors, rejected.objects(file));
            return status_once_written(written, EXIT_REJECTED);
        }
    };
    let logical = logical_name(&file.to_string_lossy());
    run_lines(&program, host, errors, &|abort| {
        Object::strict(Stage::Run, &logical, &abort.to_diagnostic())
    })
}

pub type Aborted<'a> = &'a dyn Fn(&Abort) -> String;

pub type AbortObject<'a> = &'a dyn Fn(&Abort) -> Object;

pub fn run_lines(
    program: &Program,
    host: &mut dyn Host,
    errors: &mut dyn Write,
    abort_object: AbortObject<'_>,
) -> u8 {
    let ran = run_program(program, &mut Recorded::new(host, errors));
    let (status, stop) = match ran {
        Ok(status) => (status, None),
        Err(Halt::Abort(abort)) => (EXIT_ABORT, Some(abort_object(&abort))),
        Err(Halt::Malformed(problem)) => (
            EXIT_ABORT,
            Some(Object::new(
                Stage::Internal,
                format!("internal error: {problem}"),
            )),
        ),
    };
    let _ = diagnostics::write_all(errors, stop);
    status
}

pub fn run_checked(
    program: &Program,
    host: &mut dyn Host,
    errors: &mut dyn Write,
    aborted: Aborted<'_>,
) -> u8 {
    match run_program(program, host) {
        Ok(status) => status,
        Err(halt) => {
            let (status, message) = halted_run(&halt, aborted);
            let _ = writeln!(errors, "{message}");
            status
        }
    }
}

pub fn logical_name(typed: &str) -> String {
    Path::new(typed).file_name().map_or_else(
        || typed.to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

pub fn default_output(file: &Path) -> PathBuf {
    executable_named(file.file_stem().unwrap_or(file.as_os_str()))
}

pub fn executable_named(name: &OsStr) -> PathBuf {
    let mut name = name.to_os_string();
    name.push(std::env::consts::EXE_SUFFIX);
    PathBuf::from(name)
}

pub struct Wanted<'a> {
    pub output: Option<&'a Path>,
    pub emit_rust: Option<&'a Path>,
    pub cache: Option<&'a Path>,
    pub rustc: Rustc,
    pub form: Form,
}

pub struct CheckedSource<'a> {
    pub main: &'a Path,
    pub inputs: &'a [PathBuf],
    pub default_output: &'a Path,
    pub lowered: &'a RustProgram,
    pub refused: &'a dyn Fn(&BuildError) -> String,
}

pub fn build_command(file: &Path, wanted: &Wanted) -> ExitCode {
    if english::is_english(file) {
        return english::build_command(file, wanted, &pappaya_check::check);
    }
    let source = match load(file, wanted.form) {
        Ok(source) => source,
        Err(exit) => return exit,
    };
    let program = match diagnose(&source) {
        Diagnosis::Accepted(program) => program,
        rejected if wanted.form == Form::Json => {
            return diagnostics::reported(rejected.objects(file), EXIT_REJECTED);
        }
        rejected => {
            let written = report(file, &source, rejected.diagnostics(), print_stderr);
            return exit_once_written(written, EXIT_REJECTED);
        }
    };
    let lowered = lower(
        &program,
        &logical_name(&file.to_string_lossy()),
        &source,
        excerpt,
    );
    build_checked(
        &CheckedSource {
            main: file,
            inputs: &[file.to_path_buf()],
            default_output: &default_output(file),
            lowered: &lowered,
            refused: &build_refused,
        },
        wanted,
    )
}

fn build_refused(error: &BuildError) -> String {
    match error {
        BuildError::Probe(_) | BuildError::Files(..) => {
            format!("pappaya: {}", on_one_line(&error.to_string()))
        }
        _ => format!("pappaya: {error}"),
    }
}

pub fn build_checked(checked: &CheckedSource, wanted: &Wanted) -> ExitCode {
    let output = match wanted.output {
        Some(path) => Binary::Named(path),
        None => Binary::Default(checked.default_output),
    };
    let claimed = match claim(checked.inputs, output, wanted.emit_rust, wanted.cache) {
        Ok(claimed) => claimed,
        Err(error) => {
            return stopped(
                wanted.form,
                &(checked.refused)(&error),
                build_stopped(&error),
                error.exit_status(),
            );
        }
    };
    let every_announcement_written = Cell::new(true);
    let announce = |line: &str| {
        if wanted.form == Form::Json {
            return;
        }
        let written = print_stderr(&format!("pappaya: {}", on_one_line(line)));
        every_announcement_written.set(every_announcement_written.get() && written.is_ok());
    };
    let built = build(&Request {
        program: checked.lowered,
        source: checked.main,
        output,
        emit_rust: wanted.emit_rust,
        cache: wanted.cache,
        rustc: wanted.rustc,
        announce: &announce,
        guard: &|destination, target| claimed.recheck(destination, target),
    });
    let status = match (built, wanted.form) {
        (Ok(()), Form::Text) => EXIT_SUCCESS,
        (Ok(()), Form::Json) => status_once_written(
            diagnostics::write_all(&mut standard_error(), None),
            EXIT_SUCCESS,
        ),
        (Err(error), Form::Text) => status_once_written(
            print_stderr(&(checked.refused)(&error)),
            error.exit_status(),
        ),
        (Err(error), Form::Json) => status_once_written(
            diagnostics::write_all(&mut standard_error(), Some(build_stopped(&error))),
            error.exit_status(),
        ),
    };
    ExitCode::from(if every_announcement_written.get() {
        status
    } else {
        EXIT_UNREPORTED
    })
}

pub fn build_stopped(error: &BuildError) -> Object {
    let stage = match error {
        BuildError::Clash(..) => Stage::Usage,
        BuildError::Files(..) => Stage::Build,
        BuildError::Probe(_)
        | BuildError::NoRustc(_)
        | BuildError::NotPinned(_)
        | BuildError::Rustc { .. } => Stage::Toolchain,
    };
    let object = Object::new(stage, error.to_string());
    match error.path() {
        Some(path) => object.in_file(named(path)),
        None => object,
    }
}

pub fn halted_run(halt: &Halt, aborted: Aborted<'_>) -> (u8, String) {
    let message = match halt {
        Halt::Abort(abort) => format!("{}\n", aborted(abort)),
        Halt::Malformed(problem) => format!("internal error: {}\n", on_one_line(problem)),
    };
    (EXIT_ABORT, message)
}

pub fn conformance_command(dir: &Path, spec: &Path) -> ExitCode {
    let report = crate::conformance::run_suite(dir, spec);
    let mut lines = vec![
        format!("PASS {}", report.passed.len()),
        format!("FAIL {}", report.failed.len()),
    ];
    if !report.skipped.is_empty() {
        lines.push(format!(
            "SKIPPED {} (they run only on Unix)",
            report.skipped.len()
        ));
    }
    for (path, reason) in &report.failed {
        lines.push(format!("  {}: {}", shown_path(path), on_one_line(reason)));
    }
    for (path, rule) in &report.unknown_rules {
        lines.push(format!(
            "UNKNOWN RULE: {} cites {}, which the spec does not define",
            shown_path(path),
            on_one_line(rule)
        ));
    }
    for mismatch in &report.code_table {
        lines.push(format!("CODE TABLE: {mismatch}"));
    }
    lines.push(format!("UNTESTED: {}", listed(&report.untested_rules)));
    lines.push(format!(
        "UNTESTED CODES: {}",
        listed(&report.untested_codes)
    ));
    let status = if report.is_clean() {
        EXIT_SUCCESS
    } else {
        EXIT_SUITE_FAILED
    };
    exit_once_written(print_stdout(&lines.join("\n")), status)
}

fn listed(items: &[String]) -> String {
    if items.is_empty() {
        "none".into()
    } else {
        items.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::tally;

    #[test]
    fn strict_explanation_refuses_readable_english_that_maps_to_another_program() {
        let (program, _) =
            checked_strict(r#"function main(out_0: Stdout) { print(out_0, "a"); }"#).unwrap();
        let error = verified_explanation(&program, "Say \"b\".\n".into()).unwrap_err();
        assert_eq!(
            error,
            "the generated English reads back as a different strict program"
        );
    }

    #[test]
    fn check_reads_the_source_only_as_far_as_its_one_diagnostic() {
        let source = format!("@{}", "\n".repeat(50_000));
        let diagnosis = diagnose(&source);
        let diagnostics = diagnosis.diagnostics();
        assert_eq!(diagnostics.len(), 1);
        let (written, read, _) =
            tally::counted(|| report(Path::new("a.papx"), &source, diagnostics, |_| Ok(())));
        assert!(written.is_ok());
        assert_eq!(read, 1);
    }
}
