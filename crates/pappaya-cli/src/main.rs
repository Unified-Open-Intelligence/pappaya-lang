use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use pappaya_cli::commands::Wanted;
use pappaya_cli::diagnostics::{self, Form, Object, Stage};
use pappaya_cli::english::{self, NO_SENTENCE};
use pappaya_cli::output::exit_after_stderr;
use pappaya_cli::report::{shown_usage_error, usage_message};
use pappaya_cli::{commands, fmt, internal_error};
use pappaya_rust::build::{Rustc, default_cache_dir};

const DIAGNOSTICS_FLAG: &str = "--diagnostics";
const DIAGNOSTICS_FLAG_JOINED: &str = "--diagnostics=";
const COMMANDS_WITH_THE_FORMAT: [&str; 3] = ["check", "run", "build"];
const HELP_FLAGS: [&str; 2] = ["--help", "-h"];
const HELP_IN_THE_FORMAT: &str =
    "help is not written in the versioned format: ask for it without `--diagnostics json`";
const DIAGNOSTICS_HELP: &str = "Write diagnostics to standard error in the versioned format instead of text: `json` is version 1, one JSON object per line, as spec/diagnostics-v1.md gives it";
const RUN_DIAGNOSTICS_HELP: &str = "Write diagnostics, and what the program writes to standard error, in the versioned format instead of text: `json` is version 1, one JSON object per line, as spec/diagnostics-v1.md gives it; it goes before the file, since every argument after the file goes to the program";

#[derive(Clone, Copy, ValueEnum)]
enum Diagnostics {
    Json,
}

fn form_of(diagnostics: Option<Diagnostics>) -> Form {
    let form = match diagnostics {
        Some(Diagnostics::Json) => Form::Json,
        None => Form::Text,
    };
    diagnostics::choose(form);
    form
}

#[derive(Parser)]
#[command(name = "pappaya", version, about = "The Pappaya language tool")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(
        about = "Check a Pappaya program (a strict `.papx` file, an exact English `.pap` file or a folder holding `main.pap`) and report diagnostics"
    )]
    Check {
        file: PathBuf,
        #[arg(
            long,
            help = "Print diagnostics as one JSON document on standard output (deprecated: `--diagnostics json` gives the versioned format)"
        )]
        json: bool,
        #[arg(long, value_enum, value_name = "FORM", conflicts_with = "json", help = DIAGNOSTICS_HELP)]
        diagnostics: Option<Diagnostics>,
    },
    #[command(
        about = "Check, then run a Pappaya program (`.papx`, `.pap` or a folder holding `main.pap`); the arguments after it go to the program"
    )]
    Run {
        #[arg(long, value_enum, value_name = "FORM", help = RUN_DIAGNOSTICS_HELP)]
        diagnostics: Option<Diagnostics>,
        #[arg(allow_hyphen_values = true)]
        file: PathBuf,
        #[arg(
            trailing_var_arg = true,
            allow_hyphen_values = true,
            help = "Arguments for the program's `List[String]` parameter"
        )]
        args: Vec<OsString>,
    },
    #[command(
        about = "Check a Pappaya program (a strict `.papx` file, an exact English `.pap` file or a folder holding `main.pap`), then build it into one native program with rustc"
    )]
    Build {
        file: PathBuf,
        #[arg(
            short,
            long,
            help = "Name the executable to create or replace. Without `-o`, the name must be free. A file builds in the current folder under its name without `.papx` or `.pap`. A folder builds inside itself under its own name. A folder with no name of its own, such as `/`, or whose name ends in `.pap` or `.papx` needs `-o`"
        )]
        output: Option<PathBuf>,
        #[arg(
            long,
            value_name = "DIR",
            help = "Also write the generated Rust to DIR. Use a fresh folder because this can replace `program.rs`, `program.map` and `main.rs`"
        )]
        emit_rust: Option<PathBuf>,
        #[arg(
            long,
            help = "Build with the rustc that RUSTC names, else the first on PATH, instead of the pinned rustc from the rustup root, and say which one ran, except under `--diagnostics json`, which writes nothing but its lines to standard error"
        )]
        allow_other_rustc: bool,
        #[arg(long, value_enum, value_name = "FORM", help = DIAGNOSTICS_HELP)]
        diagnostics: Option<Diagnostics>,
    },
    #[command(
        about = "Check a Pappaya program, then say it back in exact English: a `.pap` file with its chapter headings, a folder holding `main.pap` file by file, each under a `File:` line, or a strict `.papx` file without headings. For strict input, exit 3 without printing a program if the English cannot be checked and read back as the same program"
    )]
    Explain {
        #[arg(
            value_name = "FILE_OR_CODE",
            help = "Show the checked program or help for a diagnostic code"
        )]
        file: PathBuf,
        #[arg(
            long,
            requires = "other",
            conflicts_with = "reach",
            help = "Show removed and added lines of exact English. Count from 1 in each file’s explanation, including chapter headings"
        )]
        diff: bool,
        #[arg(requires = "diff", conflicts_with = "reach", value_name = "OTHER")]
        other: Option<PathBuf>,
        #[arg(
            long,
            help = "List possible outside access under its own heading after the explanation"
        )]
        reach: bool,
    },
    #[command(
        about = "Put strict Pappaya files into the one canonical layout, keeping their meaning"
    )]
    Fmt {
        #[arg(
            required_unless_present = "stdin",
            help = "Files, or folders to search for `.papx` files"
        )]
        paths: Vec<PathBuf>,
        #[arg(
            long,
            help = "Change nothing; show a diff for each file that is not formatted, and exit 1 if any"
        )]
        check: bool,
        #[arg(
            long,
            conflicts_with = "paths",
            help = "Format standard input and write the result to standard output"
        )]
        stdin: bool,
    },
    #[command(about = "Run a conformance suite and report rule coverage")]
    Conformance {
        dir: PathBuf,
        #[arg(
            long,
            default_value = "spec/pappaya-v0.md",
            help = "The spec the suite must cover, relative to the current directory"
        )]
        spec: PathBuf,
    },
}

fn is_english_build(command_line: &[OsString]) -> bool {
    command_line
        .get(1)
        .is_some_and(|command| command == "build")
        && command_line[2..]
            .iter()
            .any(|word| english::is_english(Path::new(word)))
}

fn diagnostics_option_words(words: &[OsString]) -> usize {
    match words.first() {
        Some(word) if word == DIAGNOSTICS_FLAG => 2,
        Some(word)
            if word
                .to_str()
                .is_some_and(|word| word.starts_with(DIAGNOSTICS_FLAG_JOINED)) =>
        {
            1
        }
        _ => 0,
    }
}

fn program_arguments_apart(raw: Vec<OsString>) -> (Vec<OsString>, Vec<OsString>) {
    if raw.get(1).is_none_or(|word| word != "run") {
        return (raw, Vec::new());
    }
    let options_end = 2 + diagnostics_option_words(&raw[2..]);
    if raw
        .get(options_end)
        .is_some_and(|word| HELP_FLAGS.iter().any(|flag| word == *flag))
    {
        return (raw, Vec::new());
    }
    let file_at = if raw.get(options_end).is_some_and(|word| word == "--") {
        options_end + 1
    } else {
        options_end
    };
    if raw.len() <= file_at {
        return (raw, Vec::new());
    }
    let mut command_line = raw;
    let program_arguments = command_line.split_off(file_at + 1);
    let file = command_line.split_off(file_at);
    command_line.truncate(options_end);
    command_line.push("--".into());
    command_line.extend(file);
    (command_line, program_arguments)
}

fn form_asked(command_line: &[OsString]) -> Form {
    let takes_it = command_line
        .get(1)
        .is_some_and(|command| COMMANDS_WITH_THE_FORMAT.iter().any(|name| command == *name));
    let options: Vec<&OsStr> = command_line
        .iter()
        .skip(2)
        .map(OsString::as_os_str)
        .take_while(|word| *word != "--")
        .collect();
    let joined = format!("{DIAGNOSTICS_FLAG_JOINED}json");
    let asked = options.iter().any(|word| *word == joined.as_str())
        || options
            .windows(2)
            .any(|pair| *pair == [OsStr::new(DIAGNOSTICS_FLAG), OsStr::new("json")]);
    if takes_it && asked {
        Form::Json
    } else {
        Form::Text
    }
}

fn main() -> ExitCode {
    internal_error::install();
    let (command_line, program_arguments) = program_arguments_apart(std::env::args_os().collect());
    let english_build = is_english_build(&command_line);
    let asked = form_asked(&command_line);
    diagnostics::choose(asked);
    let cli = match Cli::try_parse_from(command_line) {
        Ok(cli) => cli,
        Err(error) if asked == Form::Json => {
            let message = if error.use_stderr() {
                usage_message(error)
            } else {
                HELP_IN_THE_FORMAT.to_string()
            };
            return diagnostics::reported(
                [Object::new(Stage::Usage, message)],
                commands::EXIT_USAGE,
            );
        }
        Err(error) if error.use_stderr() => {
            let mut said = shown_usage_error(error);
            if english_build {
                said.push_str(&format!("\npappaya build: {NO_SENTENCE}"));
            }
            return exit_after_stderr(&said, commands::EXIT_USAGE);
        }
        Err(error) => {
            let _ = error.print();
            return ExitCode::SUCCESS;
        }
    };
    match cli.command {
        Command::Check {
            file,
            json,
            diagnostics,
        } => commands::check_command(&file, json, form_of(diagnostics)),
        Command::Run {
            diagnostics,
            file,
            args,
        } => commands::run_command(
            &file,
            &[args, program_arguments].concat(),
            form_of(diagnostics),
        ),
        Command::Build {
            file,
            output,
            emit_rust,
            allow_other_rustc,
            diagnostics,
        } => {
            let rustc = if allow_other_rustc {
                Rustc::Other
            } else {
                Rustc::Pinned
            };
            let cache = default_cache_dir();
            commands::build_command(
                &file,
                &Wanted {
                    output: output.as_deref(),
                    emit_rust: emit_rust.as_deref(),
                    cache: cache.as_deref(),
                    rustc,
                    form: form_of(diagnostics),
                },
            )
        }
        Command::Explain {
            file,
            other: Some(other),
            ..
        } => commands::explain_diff_command(&file, &other),
        Command::Explain {
            file, reach: true, ..
        } => commands::explain_reach_command(&file),
        Command::Explain { file, .. } => commands::explain_command(&file),
        Command::Fmt {
            stdin: true, check, ..
        } => fmt::fmt_stdin_command(check),
        Command::Fmt { paths, check, .. } => fmt::fmt_command(&paths, check),
        Command::Conformance { dir, spec } => commands::conformance_command(&dir, &spec),
    }
}
