use std::collections::HashSet;
use std::fmt::Display;
use std::fs;
use std::io::{self, IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use pappaya_interp::standard_input;
use pappaya_syntax::{FormatError, STRICT_EXTENSION, format};

use crate::colour::Colour;
use crate::commands::{EXIT_REJECTED, EXIT_SUCCESS, EXIT_UNREADABLE, EXIT_USAGE};
use crate::diff::{Destination, file_patch, unified};
use crate::output::{
    EXIT_UNREPORTED, exit_after_stderr, print_stderr, status_once_written, write_stdout,
};
use crate::report::{painted_block, shown_path};
use crate::rewrite::{Identity, Source, open};

pub const EXIT_UNFORMATTED: u8 = 1;
pub const EXIT_FORMATTER_FAULT: u8 = 70;
pub const EXIT_UNWRITABLE: u8 = 73;

const SKIPPED_FOLDERS: [&str; 1] = ["target"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Formatted,
    Unformatted,
    Rejected,
    Unreadable,
    Unwritable,
    Fault,
    Unreported,
    StdoutUnwritable,
}

impl Outcome {
    fn severity(self) -> u8 {
        match self {
            Outcome::Formatted => 0,
            Outcome::Unformatted => 1,
            Outcome::Rejected => 2,
            Outcome::Unreadable => 3,
            Outcome::Unwritable => 4,
            Outcome::Fault => 5,
            Outcome::Unreported => 6,
            Outcome::StdoutUnwritable => 7,
        }
    }

    fn worst(outcomes: impl IntoIterator<Item = Outcome>) -> Outcome {
        outcomes
            .into_iter()
            .max_by_key(|outcome| outcome.severity())
            .unwrap_or(Outcome::Formatted)
    }

    fn status(self) -> u8 {
        match self {
            Outcome::Formatted => EXIT_SUCCESS,
            Outcome::Unformatted => EXIT_UNFORMATTED,
            Outcome::Rejected => EXIT_REJECTED,
            Outcome::Unreadable => EXIT_UNREADABLE,
            Outcome::Unwritable => EXIT_UNWRITABLE,
            Outcome::Fault => EXIT_FORMATTER_FAULT,
            Outcome::Unreported | Outcome::StdoutUnwritable => EXIT_UNREPORTED,
        }
    }

    fn exit_code(self) -> ExitCode {
        ExitCode::from(self.status())
    }
}

pub fn fmt_command(paths: &[PathBuf], check: bool) -> ExitCode {
    let mut found = Vec::new();
    let mut listing = Vec::new();
    for path in paths {
        match fs::metadata(path) {
            Ok(kind) if kind.is_dir() => listing.push(search(path, &mut found)),
            _ if path.extension().and_then(|ext| ext.to_str()) == Some(STRICT_EXTENSION) => {
                found.push(path.clone())
            }
            Ok(_) => return not_strict(path, &listing),
            Err(error) => listing.push(cannot_read(path, &error)),
        }
    }
    let mut seen = HashSet::new();
    let mut formatting = Vec::new();
    for file in &found {
        let outcome = format_file(file, check, &mut seen);
        formatting.push(outcome);
        if outcome == Outcome::StdoutUnwritable {
            break;
        }
    }
    Outcome::worst(listing.into_iter().chain(formatting)).exit_code()
}

fn not_strict(path: &Path, listing: &[Outcome]) -> ExitCode {
    let written = print_stderr(&format!(
        "pappaya: {}: `fmt` formats strict Pappaya files, which end in `.{STRICT_EXTENSION}`",
        shown_path(path)
    ));
    ExitCode::from(if listing.contains(&Outcome::Unreported) {
        EXIT_UNREPORTED
    } else {
        status_once_written(written, EXIT_USAGE)
    })
}

pub fn fmt_stdin_command(check: bool) -> ExitCode {
    let mut bytes = Vec::new();
    if let Err(error) = standard_input().read_to_end(&mut bytes) {
        return exit_after_stderr(
            &format!("pappaya: cannot read standard input: {error}"),
            EXIT_UNREADABLE,
        );
    }
    let Ok(source) = String::from_utf8(bytes) else {
        return exit_after_stderr(
            "pappaya: cannot read standard input: not UTF-8 text",
            EXIT_UNREADABLE,
        );
    };
    let file = Path::new("<standard input>");
    let outcome = match format(&source).map_err(|error| refused(file, &source, error)) {
        Ok(text) if check && text != source => show_difference(&unified(
            &source,
            &text,
            file,
            Destination::Display(Colour::for_stdout()),
        )),
        Ok(_) if check => Outcome::Formatted,
        Ok(text) => match write_stdout(&text) {
            Ok(()) => Outcome::Formatted,
            Err(error) => stdout_unwritable(&error),
        },
        Err(outcome) => outcome,
    };
    outcome.exit_code()
}

pub fn search(folder: &Path, found: &mut Vec<PathBuf>) -> Outcome {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => return cannot_list(folder, &error),
    };
    let mut outcomes = Vec::new();
    let mut listed = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) => listed.push(entry),
            Err(error) => outcomes.push(cannot_list(folder, &error)),
        }
    }
    listed.sort_by_key(fs::DirEntry::path);
    for entry in listed {
        let entry_path = entry.path();
        let name = entry.file_name();
        if name.as_encoded_bytes().starts_with(b".")
            || SKIPPED_FOLDERS.iter().any(|skipped| name == *skipped)
        {
            continue;
        }
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => outcomes.push(search(&entry_path, found)),
            Ok(kind)
                if kind.is_file()
                    && entry_path.extension().and_then(|ext| ext.to_str())
                        == Some(STRICT_EXTENSION) =>
            {
                found.push(entry_path)
            }
            Ok(_) => {}
            Err(error) => outcomes.push(cannot_list(&entry_path, &error)),
        }
    }
    Outcome::worst(outcomes)
}

fn outcome_after_stderr(message: &str, outcome: Outcome) -> Outcome {
    match print_stderr(message) {
        Ok(()) => outcome,
        Err(_) => Outcome::worst([outcome, Outcome::Unreported]),
    }
}

fn cannot_read(path: &Path, error: &impl Display) -> Outcome {
    outcome_after_stderr(
        &format!("pappaya: cannot read {}: {error}", shown_path(path)),
        Outcome::Unreadable,
    )
}

fn cannot_list(folder: &Path, error: &io::Error) -> Outcome {
    outcome_after_stderr(
        &format!("pappaya: cannot list {}: {error}", shown_path(folder)),
        Outcome::Unreadable,
    )
}

fn format_file(path: &Path, check: bool, seen: &mut HashSet<Identity>) -> Outcome {
    let source = match open(path) {
        Ok(source) => source,
        Err(error) => return cannot_read(path, &error),
    };
    if check && !seen.insert(source.identity().clone()) {
        return Outcome::Formatted;
    }
    let result = format(source.text());
    act_on(path, &source, check, result)
}

fn act_on(
    path: &Path,
    source: &Source,
    check: bool,
    result: Result<String, FormatError>,
) -> Outcome {
    let text = match result {
        Ok(text) => text,
        Err(error) => return refused(path, source.text(), error),
    };
    if text == source.text() {
        return Outcome::Formatted;
    }
    if check {
        return show_difference(&file_patch(
            source.text(),
            &text,
            path.as_os_str(),
            stdout_destination(),
        ));
    }
    match source.replace(&text) {
        Ok(()) => Outcome::Formatted,
        Err(failure) => outcome_after_stderr(
            &format!("pappaya: cannot write {}: {failure}", shown_path(path)),
            Outcome::Unwritable,
        ),
    }
}

fn stdout_unwritable(error: &io::Error) -> Outcome {
    outcome_after_stderr(
        &format!("pappaya: cannot write standard output: {error}"),
        Outcome::StdoutUnwritable,
    )
}

fn stdout_destination() -> Destination {
    if io::stdout().is_terminal() {
        Destination::Display(Colour::for_stdout())
    } else {
        Destination::Patch
    }
}

fn show_difference(difference: &str) -> Outcome {
    match write_stdout(difference) {
        Ok(()) => Outcome::Unformatted,
        Err(error) => stdout_unwritable(&error),
    }
}

fn refused(file: &Path, source: &str, error: FormatError) -> Outcome {
    match error {
        FormatError::Syntax(diagnostic) => outcome_after_stderr(
            &format!(
                "{}\n",
                painted_block(file, source, &diagnostic, Colour::for_stderr())
            ),
            Outcome::Rejected,
        ),
        FormatError::Changed => outcome_after_stderr(
            &format!(
                "pappaya: {}: the formatted text would read as a different program, so the file is left as it is; this is a bug in the formatter",
                shown_path(file)
            ),
            Outcome::Fault,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Folder;

    const RANKED: [Outcome; 8] = [
        Outcome::Formatted,
        Outcome::Unformatted,
        Outcome::Rejected,
        Outcome::Unreadable,
        Outcome::Unwritable,
        Outcome::Fault,
        Outcome::Unreported,
        Outcome::StdoutUnwritable,
    ];

    #[test]
    fn the_worst_of_any_two_outcomes_is_the_later_in_the_documented_ranking() {
        for (low, lower) in RANKED.iter().enumerate() {
            for higher in &RANKED[low..] {
                assert_eq!(Outcome::worst([*lower, *higher]), *higher);
                assert_eq!(Outcome::worst([*higher, *lower]), *higher);
            }
        }
        assert_eq!(Outcome::worst([]), Outcome::Formatted);
    }

    #[test]
    fn a_formatter_fault_exits_70_and_leaves_the_file_and_its_folder_as_they_were() {
        let folder = Folder::fresh("pappaya-fault");
        let file_path = folder.path().join("f.papx");
        let text = "function main()->Int{return 1;}";
        fs::write(&file_path, text).unwrap();
        let source = open(&file_path).unwrap();
        let outcome = act_on(&file_path, &source, false, Err(FormatError::Changed));
        assert_eq!(outcome, Outcome::Fault);
        assert_eq!(outcome.status(), EXIT_FORMATTER_FAULT);
        assert_eq!(EXIT_FORMATTER_FAULT, 70);
        assert_eq!(fs::read_to_string(&file_path).unwrap(), text);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }
}
