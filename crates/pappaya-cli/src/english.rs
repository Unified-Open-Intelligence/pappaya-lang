use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use pappaya_check::resolved;
use pappaya_diag::Diagnostic;
use pappaya_diag::rules::{CORE, ENGLISH};
use pappaya_english::{
    Checked, ENGLISH_EXTENSION, FolderProblem, Kind, MAIN_FILE, Origins, Place, READING_STOPPED,
    Refusal, Refused, SaidFile, SourceFile, StrictCode, Where, english_files_in,
};
use pappaya_interp::{Abort, Host, SystemHost, standard_error};
use pappaya_rt::said_abort;
use pappaya_rust::build::BuildError;
use pappaya_rust::{Reported, lower_reported};
use pappaya_syntax::ast;

use crate::commands::{
    CheckedSource, EXIT_REJECTED, EXIT_SUCCESS, EXIT_UNREADABLE, EXIT_USAGE, Explanation, Reading,
    Wanted, build_checked, default_output, executable_named, logical_name, run_checked, run_lines,
    said, said_lines, text_arguments,
};
use crate::diagnostics::{self, Form, Object, Range, Stage, named, stopped};
use crate::output::{exit_once_written, print_stdout, status_once_written};
use crate::places::is_pappaya_source;
use crate::report::{on_one_line, shown, shown_path};

pub const NO_SENTENCE: &str = "there is no sentence to point at";

pub type Core<'a> = &'a dyn Fn(&ast::Program) -> Result<resolved::Program, Vec<Diagnostic>>;

pub fn is_english(path: &Path) -> bool {
    path.is_dir() || path.extension().and_then(|ext| ext.to_str()) == Some(ENGLISH_EXTENSION)
}

struct ProgramFiles {
    files: Vec<SourceFile>,
    main: PathBuf,
    inputs: Vec<PathBuf>,
    folder: bool,
}

pub fn load(path: &Path, form: Form) -> Result<Vec<SourceFile>, ExitCode> {
    program_files(path, form).map(|program| program.files)
}

fn program_files(path: &Path, form: Form) -> Result<ProgramFiles, ExitCode> {
    if !path.is_dir() {
        return Ok(ProgramFiles {
            files: vec![read(path, path.display().to_string(), form)?],
            main: path.to_path_buf(),
            inputs: vec![path.to_path_buf()],
            folder: false,
        });
    }
    let names = english_files_in(path).map_err(|problem| folder_refused(path, problem, form))?;
    let inputs: Vec<PathBuf> = names.iter().map(|name| path.join(name)).collect();
    let files = names
        .into_iter()
        .zip(&inputs)
        .map(|(name, input)| read(input, name, form))
        .collect::<Result<_, _>>()?;
    Ok(ProgramFiles {
        files,
        main: path.join(MAIN_FILE),
        inputs,
        folder: true,
    })
}

fn output_of(path: &Path, wanted: &Wanted) -> Result<PathBuf, ExitCode> {
    if let Some(output) = wanted.output {
        return Ok(output.to_path_buf());
    }
    if !path.is_dir() {
        return Ok(default_output(path));
    }
    let Some(name) = folder_name(path) else {
        return Err(no_default_output(
            path,
            "this folder has none",
            "this folder has none",
            wanted.form,
        ));
    };
    let binary = path.join(executable_named(&name));
    if is_pappaya_source(&binary) {
        return Err(no_default_output(
            path,
            &format!("{} would be a Pappaya file", shown_path(&binary)),
            &format!("{} would be a Pappaya file", named(&binary)),
            wanted.form,
        ));
    }
    Ok(binary)
}

fn folder_name(folder: &Path) -> Option<OsString> {
    folder.file_name().map(OsStr::to_os_string).or_else(|| {
        fs::canonicalize(folder)
            .ok()?
            .file_name()
            .map(OsStr::to_os_string)
    })
}

const BUILT_UNDER_ITS_NAME: &str = "a folder program is built under the folder's own name";

fn no_default_output(folder: &Path, why_shown: &str, why: &str, form: Form) -> ExitCode {
    stopped(
        form,
        &format!(
            "pappaya: {}: {BUILT_UNDER_ITS_NAME}, and {why_shown}; name the program with -o; {NO_SENTENCE}",
            shown_path(folder)
        ),
        Object::new(
            Stage::Usage,
            format!("{BUILT_UNDER_ITS_NAME}, and {why}; name the program with -o"),
        )
        .in_file(named(folder)),
        EXIT_USAGE,
    )
}

fn folder_refused(path: &Path, problem: FolderProblem, form: Form) -> ExitCode {
    match problem {
        FolderProblem::Unreadable(error) => unreadable(path, &error, form),
        FolderProblem::NotUtf8(name) => stopped(
            form,
            &format!(
                "pappaya: {}: the file name {} is not UTF-8: rename it; {NO_SENTENCE}",
                shown_path(path),
                shown_path(Path::new(&name))
            ),
            Object::new(
                Stage::Usage,
                format!(
                    "the file name {} is not UTF-8: rename it",
                    named(Path::new(&name))
                ),
            )
            .in_file(named(path)),
            EXIT_UNREADABLE,
        ),
        FolderProblem::NoMain => stopped(
            form,
            &format!(
                "pappaya: {}: a folder program holds its statements in `{MAIN_FILE}`; {NO_SENTENCE}",
                shown_path(path)
            ),
            Object::new(
                Stage::Usage,
                format!("a folder program holds its statements in `{MAIN_FILE}`"),
            )
            .in_file(named(path)),
            EXIT_USAGE,
        ),
    }
}

fn read(path: &Path, name: String, form: Form) -> Result<SourceFile, ExitCode> {
    fs::read_to_string(path)
        .map(|text| SourceFile { name, text })
        .map_err(|error| unreadable(path, &error, form))
}

fn unreadable(path: &Path, error: &io::Error, form: Form) -> ExitCode {
    stopped(
        form,
        &format!(
            "pappaya: cannot read {}: {}; {NO_SENTENCE}",
            shown_path(path),
            shown(&error.to_string())
        ),
        Object::new(Stage::Usage, format!("cannot read the file: {error}")).in_file(named(path)),
        EXIT_UNREADABLE,
    )
}

fn report(refused: &Refused, errors: &mut dyn Write) -> io::Result<()> {
    for refusal in &refused.refusals {
        writeln!(errors, "{}\n", refusal.rendered(&shown))?;
    }
    if refused.stopped {
        writeln!(errors, "{READING_STOPPED}")?;
    }
    Ok(())
}

fn strict_code(files: &[SourceFile], core: Core<'_>) -> Result<StrictCode, Refused> {
    pappaya_english::check_all_with(files, core).map(Checked::in_strict_code)
}

fn reported_in_lines(refused: &Refused, files: &[SourceFile], status: u8) -> ExitCode {
    diagnostics::reported_stopped(refusal_objects(refused, files), refused.stopped, status)
}

pub fn check_command(files: &[SourceFile], json: bool, form: Form, core: Core<'_>) -> ExitCode {
    if form == Form::Json {
        return match pappaya_english::check_all_with(files, core) {
            Ok(_) => diagnostics::reported([], EXIT_SUCCESS),
            Err(refused) => reported_in_lines(&refused, files, EXIT_REJECTED),
        };
    }
    if json {
        let refused = pappaya_english::check_as_before_with(files, core).err();
        let status = refused.as_ref().map_or(EXIT_SUCCESS, |_| EXIT_REJECTED);
        return exit_once_written(print_stdout(&refusals_json(refused.as_slice())), status);
    }
    match pappaya_english::check_all_with(files, core) {
        Ok(_) => ExitCode::from(EXIT_SUCCESS),
        Err(refused) => exit_once_written(report(&refused, &mut standard_error()), EXIT_REJECTED),
    }
}

pub fn explain_command(path: &Path, core: Core<'_>) -> ExitCode {
    said(explanation(path, core).map(Explanation::text))
}

pub(crate) fn explanation(path: &Path, core: Core<'_>) -> Result<Explanation, ExitCode> {
    let program = program_files(path, Form::Text)?;
    let checked = pappaya_english::check_all_with(&program.files, core).map_err(|refused| {
        exit_once_written(report(&refused, &mut standard_error()), EXIT_REJECTED)
    })?;
    let said = checked.said_back();
    let reading = if program.folder {
        Reading::Folder(said)
    } else {
        Reading::Single(said.iter().map(|file| said_lines(&file.lines)).collect())
    };
    Ok(Explanation {
        reading,
        inputs: checked.inputs().to_vec(),
    })
}

pub(crate) fn file_by_file(said: &[SaidFile]) -> String {
    said.iter()
        .map(|file| {
            format!(
                "File: {}\n{}",
                file_label(&file.name),
                said_lines(&file.lines)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn file_label(name: &str) -> String {
    let escaped = name.escape_debug().to_string();
    match escaped == name {
        true => escaped,
        false => format!("\"{escaped}\""),
    }
}

pub fn run_command(
    files: &[SourceFile],
    arguments: &[OsString],
    form: Form,
    core: Core<'_>,
) -> ExitCode {
    let mut host = SystemHost::new(text_arguments(arguments));
    let status = match form {
        Form::Text => run_english(files, &mut host, &mut standard_error(), core),
        Form::Json => run_english_lines(files, &mut host, &mut standard_error(), core),
    };
    ExitCode::from(status)
}

pub fn run_english_lines(
    files: &[SourceFile],
    host: &mut dyn Host,
    errors: &mut dyn Write,
    core: Core<'_>,
) -> u8 {
    match strict_code(files, core) {
        Ok(strict) => {
            let (origins, program) = logical_origins(&strict.origins, files);
            run_lines(&strict.program, host, errors, &|abort| {
                abort_object(&origins, &program, abort)
            })
        }
        Err(refused) => status_once_written(
            diagnostics::write_all_stopped(
                errors,
                refusal_objects(&refused, files),
                refused.stopped,
            ),
            EXIT_REJECTED,
        ),
    }
}

pub fn run_english(
    files: &[SourceFile],
    host: &mut dyn Host,
    errors: &mut dyn Write,
    core: Core<'_>,
) -> u8 {
    match strict_code(files, core) {
        Ok(strict) => {
            let (origins, program) = logical_origins(&strict.origins, files);
            run_checked(&strict.program, host, errors, &|abort| {
                aborted(&origins, &program, abort)
            })
        }
        Err(refused) => status_once_written(report(&refused, errors), EXIT_REJECTED),
    }
}

fn main_name(files: &[SourceFile]) -> &str {
    files.first().map_or("", |file| file.name.as_str())
}

fn logical_origins(origins: &Origins, files: &[SourceFile]) -> (Origins, String) {
    let typed = main_name(files);
    let logical = logical_name(typed);
    (origins.renamed(typed, &logical), logical)
}

pub fn aborted(origins: &Origins, program: &str, abort: &Abort) -> String {
    let written = origins.of(abort.span).map(|said| shown(&said.to_string()));
    said_abort(&shown(program), written.as_deref(), abort.reason)
}

fn abort_object(origins: &Origins, program: &str, abort: &Abort) -> Object {
    let object = Object::new(Stage::Run, abort.reason.in_english()).coded(
        abort.code.id(),
        CORE,
        abort.code.rule(),
    );
    match origins.of(abort.span) {
        Some(said) => in_its_sentence(object, &said.place, origins),
        None => object.in_file(program),
    }
}

fn in_its_sentence(object: Object, place: &Place, origins: &Origins) -> Object {
    let end = origins
        .end_of(place)
        .expect("a place in a program's source map is a sentence of it");
    object
        .in_file(place.file.as_str())
        .at(Range::between((place.line, place.col), end))
        .in_chapter(place.chapter.clone())
        .in_sentence(place.number)
}

fn refusal_objects(refused: &Refused, files: &[SourceFile]) -> Vec<Object> {
    let origins = Origins::read(files);
    refused
        .refusals
        .iter()
        .map(|refusal| refusal_object(refusal, &origins))
        .collect()
}

fn refusal_object(refusal: &Refusal, origins: &Origins) -> Object {
    let chapter = match refusal.kind {
        Kind::English(_) => ENGLISH,
        Kind::Core(_) => CORE,
    };
    let object = Object::new(Stage::English, refusal.message.as_str()).coded(
        refusal.code(),
        chapter,
        refusal.kind.rule(),
    );
    match &refusal.at {
        Where::Heading { title, file, line } => {
            let written = u32::try_from(refusal.sentence.chars().count())
                .expect("a heading's length fits in a column");
            object
                .in_file(file.as_str())
                .at(Range::between((*line, 1), (*line, written + 1)))
                .in_chapter(Some(title.clone()))
        }
        Where::Sentence(place) if place.number == 0 => object
            .in_file(place.file.as_str())
            .at(Range::between((1, 1), (1, 1))),
        Where::Sentence(place) => {
            let placed = in_its_sentence(object, place, origins);
            let blamed = match refusal.blamed {
                Some(blamed) => placed.at(Range::between(
                    (blamed.line, blamed.col),
                    (blamed.end_line, blamed.end_col),
                )),
                None => placed,
            };
            match (&refusal.fix, origins.words_of(place)) {
                (Some(sentence), Some((start, end))) => {
                    blamed.fixed_by(sentence, Range::between(start, end))
                }
                _ => blamed,
            }
        }
    }
}

pub fn build_refused(program: &Path, error: &BuildError) -> String {
    match error {
        BuildError::NoRustc(_) | BuildError::NotPinned(_) => {
            format!(
                "pappaya: {}; {NO_SENTENCE}",
                on_one_line(&error.to_string())
            )
        }
        BuildError::Rustc { .. } => {
            let said: Vec<String> = error.to_string().lines().map(shown).collect();
            format!(
                "pappaya: build of {}: {}",
                shown_path(program),
                said.join("\n")
            )
        }
        BuildError::Clash(..) => format!("pappaya build: {error}; {NO_SENTENCE}"),
        BuildError::Probe(_) | BuildError::Files(..) => {
            format!("pappaya: {}", on_one_line(&error.to_string()))
        }
    }
}

pub fn build_command(path: &Path, wanted: &Wanted, core: Core<'_>) -> ExitCode {
    let output = match output_of(path, wanted) {
        Ok(output) => output,
        Err(exit) => return exit,
    };
    let program = match program_files(path, wanted.form) {
        Ok(program) => program,
        Err(exit) => return exit,
    };
    let strict = match strict_code(&program.files, core) {
        Ok(strict) => strict,
        Err(refused) if wanted.form == Form::Json => {
            return reported_in_lines(&refused, &program.files, EXIT_REJECTED);
        }
        Err(refused) => {
            return exit_once_written(report(&refused, &mut standard_error()), EXIT_REJECTED);
        }
    };
    let (origins, logical) = logical_origins(&strict.origins, &program.files);
    let lowered = lower_reported(
        &strict.program,
        &logical,
        Reported::AtSentences {
            origins: &origins,
            shown,
        },
    );
    build_checked(
        &CheckedSource {
            main: &program.main,
            inputs: &program.inputs,
            default_output: &output,
            lowered: &lowered,
            refused: &|error| build_refused(path, error),
        },
        wanted,
    )
}

fn refusals_json(refusals: &[Box<Refusal>]) -> String {
    let shown: Vec<serde_json::Value> = refusals
        .iter()
        .map(|refusal| {
            let (file, line, col, chapter) = match &refusal.at {
                Where::Sentence(place) => (
                    place.file.clone(),
                    place.line,
                    place.col,
                    place.chapter.clone(),
                ),
                Where::Heading { title, file, line } => {
                    (file.clone(), *line, 1, Some(title.clone()))
                }
            };
            serde_json::json!({
                "code": refusal.code(),
                "rule": refusal.kind.rule(),
                "file": file,
                "line": line,
                "col": col,
                "chapter": chapter,
                "sentence": refusal.sentence,
                "message": refusal.message,
                "heading": refusal.heading(),
                "shapes": refusal.shapes,
            })
        })
        .collect();
    serde_json::json!({ "refusals": shown }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pappaya_diag::{Code, Span, diag};
    use serde_json::Value;

    const EXAMPLES: &str = include_str!("../../../spec/diagnostics-v1.examples.jsonl");
    const AT_THE_START: usize = 3;

    #[test]
    fn a_core_diagnostic_with_no_sentence_is_an_object_at_the_start_of_the_first_file() {
        let files = [SourceFile {
            name: "main.pap".to_string(),
            text: String::new(),
        }];
        let refused = pappaya_english::check_with(&files, |_| {
            Err(vec![diag(
                Code::BadMain,
                Span::file_start(),
                Code::BadMain.title(),
            )])
        })
        .err()
        .expect("the core refuses the program");
        let without_message = |line: &str| {
            let mut value: Value = serde_json::from_str(line).expect("a line of JSON");
            value
                .as_object_mut()
                .and_then(|object| object.remove("message"))
                .expect("a message");
            value
        };
        let written = diagnostics::line_of(&refusal_object(&refused, &Origins::read(&files)));
        let example = EXAMPLES
            .lines()
            .nth(AT_THE_START)
            .expect("the example of a core diagnostic at the start of a file");
        assert_eq!(without_message(&written), without_message(example));
    }
}
