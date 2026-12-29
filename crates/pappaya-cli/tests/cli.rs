#[cfg(unix)]
mod bounded;
mod command;
mod common;
#[cfg(unix)]
mod executable;
mod feed;
#[cfg(unix)]
mod mode;
mod run;

#[cfg(unix)]
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, Output};

use common::{Scratch, text};
#[cfg(unix)]
use mode::{bypasses_permissions, set_mode};
use pappaya_cli::commands::halted_run;
use pappaya_interp::Halt;
use run::pappaya;

#[test]
fn check_ok_is_silent() {
    let scratch = Scratch::new();
    let file = scratch.file("ok.papx", "function main() -> Int { return 1; }");
    let out = pappaya(&["check", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out.stdout), "");
    assert_eq!(text(&out.stderr), "");
}

#[test]
fn check_reports_each_diagnostic_with_a_source_excerpt() {
    let scratch = Scratch::new();
    let file = scratch.file(
        "bad.papx",
        "function main() {\n    let x: Int = \"a\";\n    x = 2;\n}\n",
    );
    let file_path = file.to_str().unwrap();
    let out = pappaya(&["check", file_path]);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(text(&out.stdout), "");
    assert_eq!(
        text(&out.stderr),
        format!(
            "{file_path}:2:18: E0100 (R1) expected Int, found String\n  |\n2 |     let x: Int = \"a\";\n  |                  ^^^\n\n\
             {file_path}:3:5: E0200 (R4) `x` is declared with `let` and cannot change; declare it with `var`\n  |\n3 |     x = 2;\n  |     ^\n  = fix: declare `x` with `var`\n\n"
        )
    );
}

#[test]
fn an_excerpt_keeps_a_tab_and_its_indent_copies_it_so_the_marks_line_up() {
    let scratch = Scratch::new();
    let file = scratch.file(
        "tabs.papx",
        "function main() -> Int {\n\treturn \"a\";\n}\n",
    );
    let file_path = file.to_str().unwrap();
    let out = pappaya(&["check", file_path]);
    assert_eq!(
        text(&out.stderr),
        format!(
            "{file_path}:2:9: E0100 (R1) expected Int, found String\n  |\n2 | \treturn \"a\";\n  | \t       ^^^\n\n"
        )
    );
}

fn marks_under(name: &str, line: &str) -> (String, String) {
    let scratch = Scratch::new();
    let file = scratch.file(
        &format!("{name}.papx"),
        &format!("function main() -> Int {{\n{line}\n}}\n"),
    );
    let out = pappaya(&["check", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(3));
    let stderr = text(&out.stderr);
    let mut lines = stderr.lines();
    let heading = lines.next().expect("a heading").to_string();
    let marks = lines.nth(2).expect("a marks line").to_string();
    (
        heading
            .rsplit_once(".papx:")
            .expect("a position")
            .1
            .to_string(),
        marks,
    )
}

#[test]
fn marks_line_up_after_emoji_and_letter_sequences() {
    let indent = |columns: usize| format!("  | {}^^^^^^^", " ".repeat(columns));
    for (name, line, column) in [
        (
            "skin",
            "    let s = \"\u{1f44d}\u{1f3fd}\"; return missing;",
            25,
        ),
        (
            "zwj",
            "    let s = \"\u{1f469}\u{200d}\u{1f4bb}\"; return missing;",
            25,
        ),
        (
            "lamalef",
            "    let s = \"\u{644}\u{627}\"; return missing;",
            25,
        ),
        (
            "wide",
            "    let s = \"\u{65e5}\u{672c}\"; return missing;",
            27,
        ),
    ] {
        let (_, marks) = marks_under(name, line);
        assert_eq!(marks, indent(column), "{name}");
    }
}

#[test]
fn a_two_digit_gutter_moves_the_tab_stops() {
    let scratch = Scratch::new();
    let file = scratch.file(
        "gutter.papx",
        "function main() -> Int {\n\n\n\n\n\n\n\n\nreturn \"a\tb\";\n}\n",
    );
    let out = pappaya(&["check", file.to_str().unwrap()]);
    let stderr = text(&out.stderr);
    let marks = stderr.lines().nth(3).expect("a marks line");
    assert_eq!(marks, "   |        ^^^^^^");
}

#[test]
fn a_span_on_a_combining_mark_is_marked_on_the_character_it_joins() {
    let (position, marks) = marks_under("combining", "    return x\u{301};");
    assert!(position.starts_with("2:13: P0003"), "{position}");
    assert_eq!(marks, "  |            ^");
}

#[test]
fn a_tab_inside_a_span_gets_marks_up_to_its_tab_stop() {
    let (position, marks) = marks_under("tabin", "return \"a\tb\";");
    assert_eq!(position, "2:8: E0100 (R1) expected Int, found String");
    assert_eq!(marks, "  |        ^^^^^^^");
    let (_, marks) = marks_under("tabs", "\treturn \"a\tb\";");
    assert_eq!(marks, "  | \t       ^^^^^^^^^^^");
}

#[test]
fn an_empty_span_at_the_end_of_the_file_gets_one_mark() {
    let scratch = Scratch::new();
    let file = scratch.file("eof.papx", "function main() {");
    let file_path = file.to_str().unwrap();
    let out = pappaya(&["check", file_path]);
    assert_eq!(
        text(&out.stderr),
        format!(
            "{file_path}:1:18: P0001 (S2) expected `}}`, found the end of the file\n  |\n1 | function main() {{\n  |                  ^\n\n"
        )
    );
}

#[test]
fn an_error_on_the_empty_last_line_still_gets_its_mark() {
    let scratch = Scratch::new();
    for (name, source, line) in [
        (
            "newline.papx",
            "function main() {\n",
            "2:1: P0001 (S2) expected `}`, found the end of the file\n  |\n2 | \n  | ^\n\n",
        ),
        (
            "empty.papx",
            "",
            "1:1: E0121 (R17) a program needs `function main()`\n  |\n1 | \n  | ^\n\n",
        ),
    ] {
        let file = scratch.file(name, source);
        let file_path = file.to_str().unwrap();
        let out = pappaya(&["check", file_path]);
        assert_eq!(text(&out.stderr), format!("{file_path}:{line}"), "{name}");
    }
}

#[test]
fn an_excerpt_from_a_file_with_crlf_line_ends_drops_the_carriage_return() {
    let scratch = Scratch::new();
    let file = scratch.file(
        "crlf.papx",
        "function main() -> Int {\r\n    retrn 1;\r\n}\r\n",
    );
    let file_path = file.to_str().unwrap();
    let out = pappaya(&["check", file_path]);
    let report = text(&out.stderr);
    assert!(report.contains("\n2 |     retrn 1;\n"), "{report}");
    assert!(!report.contains('\u{240d}'), "{report}");
}

#[test]
fn control_characters_in_an_excerpt_are_shown_not_sent_to_the_terminal() {
    let scratch = Scratch::new();
    let file = scratch.file(
        "escape.papx",
        "function main() { let s = \"\u{1b}\"; missing; }\n",
    );
    let file_path = file.to_str().unwrap();
    let out = pappaya(&["check", file_path]);
    assert_eq!(
        text(&out.stderr),
        format!(
            "{file_path}:1:32: E0101 (R3) unknown name `missing`\n  |\n1 | function main() {{ let s = \"\u{241b}\"; missing; }}\n  |                                ^^^^^^^\n\n"
        )
    );
}

#[test]
fn a_lone_carriage_return_ends_a_line_so_the_excerpt_shows_the_line_after_it() {
    let scratch = Scratch::new();
    let file = scratch.file("cr.papx", "function main() {\r missing; }\n");
    let file_path = file.to_str().unwrap();
    let out = pappaya(&["check", file_path]);
    assert_eq!(
        text(&out.stderr),
        format!(
            "{file_path}:2:2: E0101 (R3) unknown name `missing`\n  |\n2 |  missing; }}\n  |  ^^^^^^^\n\n"
        )
    );
}

#[test]
fn check_json_parses() {
    let scratch = Scratch::new();
    let file = scratch.file("bad.papx", "function main() { let x = 1; x = 2; }");
    let out = pappaya(&["check", "--json", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(3));
    let document: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid JSON");
    assert_eq!(document["diagnostics"][0]["code"], "E0200");
    assert_eq!(
        document["diagnostics"][0]["fix"]["edits"][0]["replacement"],
        "var"
    );
}

#[test]
fn check_json_inserts_a_missing_semicolon_before_the_gap() {
    for gap in ["\n    ", " "] {
        let scratch = Scratch::new();
        let source = format!("function main() {{\n    let x = 1{gap}let y = 2;\n}}\n");
        let file = scratch.file("missing-semicolon.papx", &source);
        let out = pappaya(&["check", "--json", file.to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(3));
        assert_eq!(text(&out.stderr), "");
        assert_eq!(
            text(&out.stdout),
            concat!(
                r#"{"diagnostics":[{"code":"P0001","fix":{"edits":[{"replacement":";","span":{"col":14,"end_col":14,"end_line":2,"line":2}}],"message":"insert `;`"},"message":"expected `;`, found `let`","rule":"S2","span":{"col":14,"end_col":14,"end_line":2,"line":2}}]}"#,
                "\n"
            )
        );
    }
}

#[test]
fn check_json_when_valid_is_an_empty_document() {
    let scratch = Scratch::new();
    let file = scratch.file("ok.papx", "function main() {}");
    let out = pappaya(&["check", "--json", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let document: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid JSON");
    assert_eq!(document, serde_json::json!({"diagnostics": []}));
}

#[test]
fn run_prints_value() {
    let scratch = Scratch::new();
    let file = scratch.file(
        "run.papx",
        "function main() -> List[String] { return [\"a\", to_string(2 + 3)]; }",
    );
    let out = pappaya(&["run", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out.stdout), "[\"a\", \"5\"]\n");
}

#[test]
fn run_abort_exit_2() {
    let scratch = Scratch::new();
    let file = scratch.file(
        "abort.papx",
        "function main() -> Int {\n    let z = 0;\n    return 1 / z;\n}\n",
    );
    let out = pappaya(&["run", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(text(&out.stdout), "");
    assert_eq!(
        text(&out.stderr),
        "abort.papx:3:12: R0003 (R15) division by zero\n  |\n3 |     return 1 / z;\n  |            ^^^^^\n\n"
    );
}

#[test]
fn run_refuses_a_program_with_errors() {
    let scratch = Scratch::new();
    let file = scratch.file("bad.papx", "function main() -> Int { return \"a\"; }");
    let out = pappaya(&["run", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(text(&out.stdout), "");
    assert!(text(&out.stderr).contains("E0100 (R1)"));
    let unparsed = scratch.file("unparsed.papx", "function main( {}");
    let out = pappaya(&["run", unparsed.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(text(&out.stdout), "");
    assert!(text(&out.stderr).contains("P0001 (S2)"));
}

#[test]
fn a_missing_path_exits_66_whatever_its_name_ends_in() {
    let scratch = Scratch::new();
    for command in ["check", "run", "build", "explain"] {
        for name in ["absent", "absent.ppx", "absent.papx", "absent.pap"] {
            let missing = scratch.dir().join(name);
            let out = pappaya(&[command, missing.to_str().unwrap()]);
            assert_eq!(out.status.code(), Some(66), "{command} {name}");
            assert!(
                text(&out.stderr)
                    .starts_with(&format!("pappaya: cannot read {}: ", missing.display())),
                "{command} {name}"
            );
        }
    }
}

#[test]
fn wrong_extension_exit_64() {
    let scratch = Scratch::new();
    let file = scratch.file("main.ppx", "function main() {}");
    for command in ["check", "run"] {
        let out = pappaya(&[command, file.to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(64));
        assert!(text(&out.stderr).contains(".papx"));
    }
}

fn pappaya_with_switches(args: &[&str], switches: &[(&str, &str)]) -> Output {
    command::pappaya()
        .args(args)
        .envs(switches.iter().copied())
        .output()
        .expect("pappaya runs")
}

fn without_escapes(coloured: &str) -> String {
    let mut plain = String::new();
    let mut rest = coloured;
    while let Some(start) = rest.find('\x1b') {
        plain.push_str(&rest[..start]);
        let end = rest[start..].find('m').expect("an escape ends in m");
        rest = &rest[start + end + 1..];
    }
    plain.push_str(rest);
    plain
}

#[test]
fn diagnostics_are_coloured_only_when_asked_and_no_color_wins() {
    let scratch = Scratch::new();
    let file = scratch.file(
        "bad.papx",
        "function main() {\n    let x: Int = \"a\";\n    x = 2;\n}\n",
    );
    let file_path = file.to_str().unwrap();
    let plain = text(&pappaya(&["check", file_path]).stderr);
    let forced = pappaya_with_switches(&["check", file_path], &[("CLICOLOR_FORCE", "1")]);
    assert_eq!(forced.status.code(), Some(3));
    let coloured = text(&forced.stderr);
    for piece in [
        format!("\x1b[1m{file_path}:2:18:\x1b[0m"),
        "\x1b[1;31mE0100 (R1)\x1b[0m".to_owned(),
        "\x1b[1mexpected Int, found String\x1b[0m".to_owned(),
        "\x1b[1;34m2 |\x1b[0m".to_owned(),
        "\x1b[1;31m^^^\x1b[0m".to_owned(),
        "\x1b[1;36m= fix:\x1b[0m".to_owned(),
    ] {
        assert!(coloured.contains(&piece), "{piece:?} in {coloured:?}");
    }
    assert_eq!(without_escapes(&coloured), plain);
    let both = [("CLICOLOR_FORCE", "1"), ("NO_COLOR", "1")];
    assert_eq!(
        text(&pappaya_with_switches(&["check", file_path], &both).stderr),
        plain
    );
    let json = pappaya_with_switches(&["check", "--json", file_path], &[("CLICOLOR_FORCE", "1")]);
    assert!(!text(&json.stdout).contains('\x1b'));
    assert!(!text(&json.stderr).contains('\x1b'));
}

#[test]
fn parse_error_reported_as_diagnostic() {
    let scratch = Scratch::new();
    let file = scratch.file("parse.papx", "function main() {\n    let x = 1\n}\n");
    let file_path = file.to_str().unwrap();
    let out = pappaya(&["check", file_path]);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(
        text(&out.stderr),
        format!(
            "{file_path}:2:14: P0001 (S2) expected `;`, found `}}`\n  |\n2 |     let x = 1\n  |              ^\n  = fix: insert `;`\n\n"
        )
    );
}

#[test]
fn a_bad_command_line_exits_64_and_help_exits_0() {
    for args in [&["run"][..], &["check", "x.papx", "--jsn"], &["frobnicate"]] {
        let output = pappaya(args);
        assert_eq!(output.status.code(), Some(64), "{args:?}");
        assert!(text(&output.stderr).contains("Usage"), "{args:?}");
    }
    assert_eq!(pappaya(&["--help"]).status.code(), Some(0));
    assert_eq!(pappaya(&["--version"]).status.code(), Some(0));
}

#[test]
fn a_deeply_nested_value_prints_from_the_command_line() {
    let scratch = Scratch::new();
    let file = scratch.file(
        "deep.papx",
        "enum Chain { End, Link(Int, Chain) }\nfunction build(n: Int) -> Chain { if n == 0 { return Chain.End; } return Chain.Link(n, build(n - 1)); }\nfunction main() -> Chain { return build(9000); }\n",
    );
    let output = pappaya(&["run", file.to_str().expect("utf-8 path")]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).starts_with("Chain.Link(9000, "));
}

#[test]
fn run_passes_every_later_argument_to_the_program() {
    let scratch = Scratch::new();
    let file = scratch.file(
        "args.papx",
        "function main(args: List[String]) -> List[String] { return args; }",
    );
    let out = pappaya(&[
        "run",
        file.to_str().unwrap(),
        "-v",
        "--help",
        "x y",
        "--",
        "z",
    ]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        text(&out.stdout),
        "[\"-v\", \"--help\", \"x y\", \"--\", \"z\"]\n"
    );
    let out = pappaya(&["run", file.to_str().unwrap(), "--", "first"]);
    assert_eq!(text(&out.stdout), "[\"--\", \"first\"]\n");
    let out = pappaya(&["run", file.to_str().unwrap(), "--"]);
    assert_eq!(text(&out.stdout), "[\"--\"]\n");
}

#[cfg(unix)]
#[test]
fn run_replaces_bad_bytes_in_arguments() {
    use std::os::unix::ffi::OsStrExt;
    let scratch = Scratch::new();
    let file = scratch.file(
        "args.papx",
        "function main(args: List[String]) -> List[String] { return args; }",
    );
    let out = command::pappaya()
        .arg("run")
        .arg(&file)
        .arg(std::ffi::OsStr::from_bytes(b"caf\xe9"))
        .output()
        .expect("pappaya runs");
    assert_eq!(text(&out.stdout), "[\"caf\u{fffd}\"]\n");
}

#[test]
fn run_writes_and_reads_real_files() {
    let scratch = Scratch::new();
    let target = scratch.dir().join("out.txt");
    let file = scratch.file(
        "files.papx",
        "function main(fs: Fs, args: List[String]) -> Result[String, IoError] {\n    write_file(fs, args[0], \"saved\")?;\n    return read_file(fs, args[0]);\n}\n",
    );
    let out = pappaya(&["run", file.to_str().unwrap(), target.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out.stdout), "\"saved\"\n");
    assert_eq!(std::fs::read_to_string(&target).expect("written"), "saved");
}

#[cfg(unix)]
#[test]
fn run_reports_host_failures_as_io_errors() {
    let scratch = Scratch::new();
    let locked = scratch.file("locked.txt", "secret");
    set_mode(&locked, 0o000);
    let bytes = scratch.dir().join("bytes.txt");
    std::fs::write(&bytes, b"\xff\xfe").expect("bytes");
    let file = scratch.file(
        "read.papx",
        "function main(fs: Fs, args: List[String]) -> Result[String, IoError] { return read_file(fs, args[0]); }",
    );
    let program = file.to_str().unwrap();
    let privileged = bypasses_permissions();
    let cases = [
        (locked.clone(), "Denied"),
        (bytes, "NotText"),
        (scratch.dir().to_path_buf(), "Failed"),
        (scratch.dir().join("missing"), "NotFound"),
    ];
    for (path, failure) in cases {
        if privileged && failure == "Denied" {
            continue;
        }
        let file_path = path.to_str().unwrap();
        let out = pappaya(&["run", program, file_path]);
        assert_eq!(out.status.code(), Some(1), "{failure}");
        assert_eq!(
            text(&out.stderr),
            format!("error: IoError.{failure}(\"{file_path}\")\n")
        );
    }
    set_mode(&locked, 0o600);
}

#[cfg(unix)]
#[test]
fn check_json_under_a_file_size_limit_is_ended_by_the_signal_rather_than_cut_short_quietly() {
    let scratch = Scratch::new();
    let source = (0..60)
        .map(|n| format!("function f{n}() -> Int {{ return missing{n}; }}\n"))
        .collect::<String>();
    let program = scratch.file("errors.papx", &source);
    let out = command::colourless(Command::new("sh"))
        .current_dir(scratch.dir())
        .arg("-c")
        .arg("ulimit -f 1; exec \"$0\" check --json \"$1\" > out.json")
        .arg(env!("CARGO_BIN_EXE_pappaya"))
        .arg(&program)
        .output()
        .unwrap();
    assert!(
        std::fs::metadata(scratch.dir().join("out.json"))
            .unwrap()
            .len()
            >= 512
    );
    assert_eq!(
        out.status.signal(),
        Some(libc::SIGXFSZ),
        "{}",
        text(&out.stderr)
    );
}

#[cfg(unix)]
#[test]
fn run_under_a_file_size_limit_is_ended_by_the_signal_or_reports_an_io_error_once_it_is_ignored() {
    let scratch = Scratch::new();
    let program = scratch.file(
        "big.papx",
        &format!(
            "function main(fs: Fs, args: List[String]) -> Result[Unit, IoError] {{\n    return write_file(fs, args[0], \"{}\");\n}}\n",
            "x".repeat(3000)
        ),
    );
    for (name, prelude) in [("ignored", "trap '' XFSZ; "), ("default", "")] {
        let out = command::colourless(Command::new("sh"))
            .current_dir(scratch.dir())
            .arg("-c")
            .arg(format!(
                "{prelude}ulimit -f 1; exec \"$0\" run \"$1\" out.txt"
            ))
            .arg(env!("CARGO_BIN_EXE_pappaya"))
            .arg(&program)
            .output()
            .unwrap();
        if name == "ignored" {
            assert_eq!(out.status.code(), Some(1), "{name}: {}", text(&out.stderr));
            assert_eq!(
                text(&out.stderr),
                "error: IoError.Failed(\"out.txt\")\n",
                "{name}"
            );
        } else {
            assert_eq!(
                out.status.signal(),
                Some(libc::SIGXFSZ),
                "{name}: {}",
                text(&out.stderr)
            );
        }
    }
}

#[test]
fn run_exits_1_when_main_returns_err() {
    let scratch = Scratch::new();
    let file = scratch.file(
        "err.papx",
        "function main(out: Stdout) -> Result[Unit, String] {\n    write(out, \"partial\");\n    return Err(\"bad input\");\n}\n",
    );
    let out = pappaya(&["run", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "partial");
    assert_eq!(text(&out.stderr), "error: bad input\n");
}

fn run_program_with(
    scratch: &Scratch,
    source: &str,
    args: &[&str],
    stdin: std::process::Stdio,
) -> Output {
    let file = scratch.file("program.papx", source);
    command::pappaya()
        .arg("run")
        .arg(&file)
        .args(args)
        .current_dir(scratch.dir())
        .stdin(stdin)
        .output()
        .expect("pappaya runs")
}

#[cfg(unix)]
fn run_in_shell(scratch: &Scratch, source: &str, redirect: &str) -> Output {
    let file = scratch.file("program.papx", source);
    command::colourless(Command::new("sh"))
        .arg("-c")
        .arg(format!("exec \"$0\" run \"$1\" {redirect}"))
        .arg(env!("CARGO_BIN_EXE_pappaya"))
        .arg(&file)
        .output()
        .expect("sh runs pappaya")
}

#[cfg(unix)]
const PRINTS: &str = "function main(out: Stdout) {\n    print(out, \"lost\");\n}\n";
#[cfg(unix)]
const FAILS: &str = "function main() -> Result[Unit, String] {\n    return Err(\"lost\");\n}\n";

#[cfg(unix)]
#[test]
fn a_stream_closed_before_start_behaves_like_dev_null() {
    let scratch = Scratch::new();
    let out = run_in_shell(&scratch, PRINTS, ">&-");
    assert_eq!(
        (out.status.code(), text(&out.stderr)),
        (Some(0), String::new())
    );
    let out = run_in_shell(&scratch, FAILS, "2>&-");
    assert_eq!(
        (out.status.code(), text(&out.stdout)),
        (Some(1), String::new())
    );
    let out = run_in_shell(&scratch, READS_ALL, "<&-");
    assert_eq!(
        (out.status.code(), text(&out.stdout)),
        (Some(0), "\"\"\n".to_string())
    );
}

#[cfg(unix)]
#[test]
fn dev_null_opened_for_reading_and_writing_is_an_ordinary_stream() {
    let scratch = Scratch::new();
    for redirect in ["1<>/dev/null", "1<>/dev/null 2<>/dev/null"] {
        let out = run_in_shell(&scratch, PRINTS, redirect);
        assert_eq!(out.status.code(), Some(0), "{redirect}");
    }
    let out = run_in_shell(&scratch, READS_ALL, "0<>/dev/null");
    assert_eq!(
        (out.status.code(), text(&out.stdout)),
        (Some(0), "\"\"\n".to_string())
    );
    let out = run_in_shell(&scratch, READS_A_LINE, "0<>/dev/null");
    assert_eq!(
        (out.status.code(), text(&out.stdout)),
        (Some(0), "None\n".to_string())
    );
    let file = scratch.file("prints.papx", PRINTS);
    let out = command::pappaya()
        .arg("run")
        .arg(&file)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .expect("pappaya runs");
    assert_eq!(out.code(), Some(0));
}

#[cfg(unix)]
#[test]
fn a_write_to_a_read_only_stderr_aborts_with_status_2() {
    let scratch = Scratch::new();
    let read_only = std::fs::File::open(scratch.file("read-only.txt", "")).expect("opened");
    let file = scratch.file("fails.papx", FAILS);
    let out = bounded::output(bounded::started(
        command::pappaya()
            .arg("run")
            .arg(&file)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(read_only),
    ));
    assert_eq!(
        (out.status.code(), text(&out.stdout)),
        (Some(2), String::new())
    );
}

#[cfg(unix)]
const READS_ALL: &str =
    "function main(input: Stdin) -> Result[String, IoError] {\n    return read_all(input);\n}\n";
#[cfg(unix)]
const READS_A_LINE: &str = "function main(input: Stdin) -> Result[Option[String], IoError] {\n    return read_line(input);\n}\n";

#[cfg(unix)]
#[test]
fn unreadable_standard_input_is_a_failure_not_the_end() {
    let scratch = Scratch::new();
    for program in [READS_ALL, READS_A_LINE] {
        let write_only =
            std::fs::File::create(scratch.dir().join("write-only.txt")).expect("created");
        let out = run_program_with(&scratch, program, &[], write_only.into());
        assert_eq!(out.status.code(), Some(1), "{program}");
        assert_eq!(
            text(&out.stderr),
            "error: IoError.Failed(\"standard input\")\n"
        );
    }
    let out = run_program_with(&scratch, READS_ALL, &[], std::process::Stdio::null());
    assert_eq!(
        (out.status.code(), text(&out.stdout)),
        (Some(0), "\"\"\n".to_string())
    );
    let out = run_program_with(&scratch, READS_A_LINE, &[], std::process::Stdio::null());
    assert_eq!(
        (out.status.code(), text(&out.stdout)),
        (Some(0), "None\n".to_string())
    );
}

#[test]
fn read_line_drops_a_crlf_ending_on_the_real_host() {
    use std::process::Stdio;
    let scratch = Scratch::new();
    let file = scratch.file(
        "line.papx",
        "function main(input: Stdin) -> Result[Int, IoError] {\n    match read_line(input)? {\n        Some(line) => {\n            return Ok(len(line));\n        }\n        None => {\n            return Ok(0);\n        }\n    }\n}\n",
    );
    let child = command::pappaya()
        .arg("run")
        .arg(&file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("pappaya starts");
    let out = feed::output(child, b"a\r\nb\r\n");
    assert_eq!(
        (out.status.code(), text(&out.stdout)),
        (Some(0), "1\n".to_string())
    );
}

#[test]
fn write_file_replaces_the_whole_file_on_the_real_host() {
    let scratch = Scratch::new();
    let out = run_program_with(
        &scratch,
        "function main(fs: Fs) -> Result[String, IoError] {\n    write_file(fs, \"notes.txt\", \"a longer first text\")?;\n    write_file(fs, \"notes.txt\", \"second\")?;\n    return read_file(fs, \"./notes.txt\");\n}\n",
        &[],
        std::process::Stdio::null(),
    );
    assert_eq!(text(&out.stdout), "\"second\"\n");
    let mut left: Vec<String> = std::fs::read_dir(scratch.dir())
        .expect("listed")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    left.sort();
    assert_eq!(left, ["notes.txt", "program.papx"]);
}

#[test]
fn write_file_into_a_missing_folder_is_not_found_on_the_real_host() {
    let scratch = Scratch::new();
    let out = run_program_with(
        &scratch,
        "function main(fs: Fs) -> Result[Unit, IoError] {\n    return write_file(fs, \"sub/notes.txt\", \"x\");\n}\n",
        &[],
        std::process::Stdio::null(),
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        "error: IoError.NotFound(\"sub/notes.txt\")\n"
    );
}

#[cfg(unix)]
#[test]
fn write_file_keeps_the_file_it_writes_to() {
    use std::os::unix::fs::MetadataExt;
    let scratch = Scratch::new();
    let private = scratch.file("private.txt", "old");
    set_mode(&private, 0o600);
    let script = scratch.file("script.sh", "old");
    set_mode(&script, 0o755);
    let other_name = scratch.dir().join("other-name.txt");
    std::fs::hard_link(&private, &other_name).expect("linked");
    let program = "function main(fs: Fs, args: List[String]) -> Result[Unit, IoError] {\n    return write_file(fs, args[0], \"new\");\n}\n";
    for target in ["private.txt", "script.sh", "/dev/null"] {
        let out = run_program_with(&scratch, program, &[target], std::process::Stdio::null());
        assert_eq!(
            out.status.code(),
            Some(0),
            "{target}: {}",
            text(&out.stderr)
        );
    }
    let mode = |path: &std::path::Path| std::fs::metadata(path).expect("metadata").mode() & 0o777;
    assert_eq!(mode(&private), 0o600);
    assert_eq!(mode(&script), 0o755);
    assert_eq!(std::fs::read_to_string(&script).expect("read"), "new");
    assert_eq!(std::fs::read_to_string(&other_name).expect("read"), "new");
}

#[test]
fn a_program_path_may_start_with_a_hyphen() {
    let scratch = Scratch::new();
    scratch.file(
        "-args.papx",
        "function main(args: List[String]) -> List[String] { return args; }",
    );
    let out = command::pappaya()
        .args(["run", "-args.papx", "--", "first"])
        .current_dir(scratch.dir())
        .output()
        .expect("pappaya runs");
    assert_eq!(
        text(&out.stdout),
        "[\"--\", \"first\"]\n",
        "{}",
        text(&out.stderr)
    );
    let out = command::pappaya()
        .args(["run", "--", "-args.papx", "--"])
        .current_dir(scratch.dir())
        .output()
        .expect("pappaya runs");
    assert_eq!(text(&out.stdout), "[\"--\"]\n", "{}", text(&out.stderr));
}

#[test]
fn output_written_before_an_abort_comes_out_before_the_report() {
    let scratch = Scratch::new();
    let file = scratch.file(
        "abort.papx",
        "function main(out: Stdout) -> Int {\n    print(out, \"before\");\n    let zero = 0;\n    return 1 / zero;\n}\n",
    );
    let both = std::fs::File::create(scratch.dir().join("both.txt")).expect("created");
    let status = command::pappaya()
        .arg("run")
        .arg(&file)
        .stdout(both.try_clone().expect("cloned"))
        .stderr(both)
        .status()
        .expect("pappaya runs");
    assert_eq!(status.code(), Some(2));
    let written = std::fs::read_to_string(scratch.dir().join("both.txt")).expect("read");
    assert!(written.starts_with("before\n"), "{written}");
    assert!(written.contains("R0003 (R15)"), "{written}");
}

#[cfg(unix)]
#[test]
fn output_still_arrives_when_the_streams_cannot_be_duplicated() {
    let scratch = Scratch::new();
    let file = scratch.file(
        "value.papx",
        "function main(out: Stdout) -> Int {\n    print(out, \"first\");\n    return 7;\n}\n",
    );
    let out = command::colourless(Command::new("sh"))
        .arg("-c")
        .arg("ulimit -n 4 && exec \"$0\" run \"$1\"")
        .arg(env!("CARGO_BIN_EXE_pappaya"))
        .arg(&file)
        .output()
        .expect("sh runs pappaya");
    assert_eq!(
        (out.status.code(), text(&out.stdout)),
        (Some(0), "first\n7\n".to_string()),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn run_help_shows_help_and_a_program_keeps_its_own_help_flag() {
    for help in ["--help", "-h"] {
        let out = pappaya(&["run", help]);
        assert_eq!(out.status.code(), Some(0), "{help}: {}", text(&out.stderr));
        assert!(text(&out.stdout).contains("Usage"), "{help}");
    }
    let scratch = Scratch::new();
    let file = scratch.file(
        "args.papx",
        "function main(args: List[String]) -> List[String] { return args; }",
    );
    let out = pappaya(&["run", file.to_str().unwrap(), "--help"]);
    assert_eq!(text(&out.stdout), "[\"--help\"]\n");
}

#[cfg(unix)]
#[test]
fn a_refused_write_aborts_even_with_no_descriptor_to_spare() {
    use std::process::Stdio;
    let scratch = Scratch::new();
    let read_only =
        || Stdio::from(std::fs::File::open(scratch.file("read-only.txt", "")).expect("opened"));
    let result = scratch.file(
        "result.papx",
        "function main() -> Int {\n    return 7;\n}\n",
    );
    let writes = scratch.file(
        "writes.papx",
        "function main(err: Stderr) {\n    write(err, \"x\");\n}\n",
    );
    let limited = |file: &std::path::Path| {
        let mut command = command::colourless(Command::new("sh"));
        command
            .arg("-c")
            .arg("ulimit -n 4 && exec \"$0\" run \"$1\"")
            .arg(env!("CARGO_BIN_EXE_pappaya"))
            .arg(file)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    };
    let out = limited(&result)
        .stdout(read_only())
        .output()
        .expect("sh runs pappaya");
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains("R0005 (R18) the result of `main` could not be written"),
        "{}",
        text(&out.stderr)
    );
    let out = limited(&writes)
        .stderr(read_only())
        .output()
        .expect("sh runs pappaya");
    assert_eq!(
        (out.status.code(), text(&out.stdout)),
        (Some(2), String::new())
    );
    let out = limited(&writes).output().expect("sh runs pappaya");
    assert_eq!(
        (out.status.code(), text(&out.stderr)),
        (Some(0), "x".to_string())
    );
}

#[test]
fn only_the_exact_help_words_are_reserved_after_run() {
    let scratch = Scratch::new();
    scratch.file(
        "--help=x.papx",
        "function main(args: List[String]) -> List[String] { return args; }",
    );
    let out = command::pappaya()
        .args(["run", "--help=x.papx", "a"])
        .current_dir(scratch.dir())
        .output()
        .expect("pappaya runs");
    assert_eq!(
        (out.status.code(), text(&out.stdout)),
        (Some(0), "[\"a\"]\n".to_string()),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn marks_line_up_under_wide_characters_and_cover_them_whole() {
    let scratch = Scratch::new();
    let file = scratch.file("wide.papx", "function main() { let x = \"界界\"; @ }\n");
    let file_path = file.to_str().unwrap();
    let out = pappaya(&["check", file_path]);
    let report = text(&out.stderr);
    let lines: Vec<&str> = report.lines().collect();
    assert!(
        lines[0].starts_with(&format!("{file_path}:1:33:")),
        "{report}"
    );
    assert_eq!(lines[2], "1 | function main() { let x = \"界界\"; @ }");
    assert_eq!(lines[3], format!("  | {}^", " ".repeat(34)));
    let file = scratch.file(
        "wide-value.papx",
        "function main() { let x: Int = \"界界\"; }\n",
    );
    let report = text(&pappaya(&["check", file.to_str().unwrap()]).stderr);
    assert!(
        report.contains(&format!("  | {}^^^^^^\n", " ".repeat(31))),
        "{report}"
    );
}

#[test]
fn marks_cover_a_tab_inside_the_span_and_an_emoji_sequence_as_the_terminal_shows_them() {
    let scratch = Scratch::new();
    let file = scratch.file("tab.papx", "function main() { let x: Int = \"a\tb\"; }\n");
    let report = text(&pappaya(&["check", file.to_str().unwrap()]).stderr);
    let lines: Vec<&str> = report.lines().collect();
    assert_eq!(lines[2], "1 | function main() { let x: Int = \"a\tb\"; }");
    assert_eq!(lines[3], format!("  | {}^^^^^^^", " ".repeat(31)));
    let file = scratch.file(
        "emoji.papx",
        "function main() { let x = \"\u{1f469}\u{200d}\u{1f4bb}\"; @ }\n",
    );
    let report = text(&pappaya(&["check", file.to_str().unwrap()]).stderr);
    assert_eq!(
        report.lines().nth(3),
        Some(format!("  | {}^", " ".repeat(32)).as_str()),
        "{report}"
    );
}

#[test]
fn a_control_character_never_reaches_the_terminal_from_a_heading() {
    let scratch = Scratch::new();
    let file = scratch.file("bell\u{7}.papx", "function main() { \u{7} }\n");
    let report = text(&pappaya(&["check", file.to_str().unwrap()]).stderr);
    assert!(!report.contains('\u{7}'), "{report:?}");
    assert!(
        report.contains("bell\u{2407}.papx:1:19: P0003 (S1) unknown character `\u{2407}`"),
        "{report:?}"
    );
}

#[test]
fn a_conformance_folder_with_a_line_break_in_its_name_is_reported_on_one_line() {
    let scratch = Scratch::new();
    let spec = repo_root_spec();
    for (separator, picture) in [
        ('\n', '\u{240a}'),
        ('\u{2028}', '\u{2424}'),
        ('\u{2029}', '\u{00b6}'),
    ] {
        let out = command::pappaya()
            .current_dir(scratch.dir())
            .arg("conformance")
            .arg(format!("no{separator}such"))
            .arg("--spec")
            .arg(&spec)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        let report = text(&out.stdout);
        assert!(
            report.starts_with(&format!(
                "PASS 0\nFAIL 1\n  no{picture}such: cannot list no{picture}such: No such file or directory (os error 2)\nUNTESTED: "
            )),
            "{report:?}"
        );
    }
}

fn repo_root_spec() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/pappaya-v0.md")
}

#[test]
fn a_malformed_halt_prints_an_internal_error_with_the_abort_status() {
    let problem =
        "this program was not proven by the checker: a value should be a Bool, but it is 7";
    assert_eq!(
        halted_run(&Halt::Malformed(problem.to_string()), &|_| String::new()),
        (2, format!("internal error: {problem}\n"))
    );
}

const CLOSED_STDOUT_TEST: &str = "run_aborts_when_standard_output_is_gone";
const SUMMARY: &str = "test result: ok. 1 passed; 0 failed; 0 ignored;";

fn shown(out: &Output) -> String {
    format!(
        "status {}\nstdout:\n{}\nstderr:\n{}",
        out.status,
        text(&out.stdout),
        text(&out.stderr)
    )
}

fn tests_in_this_binary() -> Vec<String> {
    let out = Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--list", "--format", "terse"])
        .output()
        .expect("this test binary lists its tests");
    assert!(out.status.success(), "{}", shown(&out));
    text(&out.stdout)
        .lines()
        .filter_map(|line| line.rsplit_once(": "))
        .map(|(name, _)| name.to_string())
        .collect()
}

#[test]
fn the_closed_stdout_test_is_not_in_this_binary() {
    let here = tests_in_this_binary();
    assert!(
        here.iter().any(|name| name == "check_ok_is_silent"),
        "{here:?}"
    );
    assert!(
        !here
            .iter()
            .any(|name| name.rsplit("::").next() == Some(CLOSED_STDOUT_TEST)),
        "{here:?}"
    );
}

#[test]
fn one_passing_test_prints_the_summary_the_recheck_command_looks_for() {
    let out = Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", "check_ok_is_silent"])
        .output()
        .expect("this test binary runs one test");
    assert!(out.status.success(), "{}", shown(&out));
    let run = text(&out.stdout);
    assert!(run.lines().any(|line| line.starts_with(SUMMARY)), "{run}");
    assert!(include_str!("README.md").contains(&format!("grep -qF '{SUMMARY}'")));
}

#[cfg(unix)]
fn recheck_block() -> &'static str {
    let readme = include_str!("README.md");
    let start = readme.find("```sh\n").expect("the recheck block") + "```sh\n".len();
    let length = readme[start..].find("```").expect("the block's end");
    &readme[start..start + length]
}

#[cfg(unix)]
struct Recheck {
    status: Option<i32>,
    stdout: String,
    cargo_runs: usize,
    left_behind: usize,
    first_log: std::path::PathBuf,
    first_log_text: Option<String>,
}

#[cfg(unix)]
impl Recheck {
    fn folder(&self) -> &std::path::Path {
        self.first_log.parent().expect("the log's folder")
    }

    fn reports_the_first_log(&self) -> bool {
        let line = format!(
            "run 1 failed after 0 passed; its output is in {}\n",
            self.first_log.display()
        );
        self.stdout.ends_with(&line)
    }
}

#[cfg(unix)]
const CARGO_ARGUMENTS: [&str; 6] = ["test", "-q", "-p", "pappaya-cli", "--test", "closed_stdout"];

#[cfg(unix)]
fn fake_cargo(then: &str) -> String {
    let each: String = CARGO_ARGUMENTS
        .iter()
        .enumerate()
        .map(|(at, argument)| format!(" && [ \"${}\" = '{argument}' ]", at + 1))
        .collect();
    format!(
        "#!/bin/sh\necho run >> \"$RECHECK_COUNT\"\n[ \"$#\" -eq {} ]{each} || {{ echo \"cargo got $# arguments: $*\"; exit 101; }}\n{then}\n",
        CARGO_ARGUMENTS.len()
    )
}

#[cfg(unix)]
#[test]
fn the_fake_cargo_takes_exactly_the_six_arguments_of_the_recheck() {
    let scratch = Scratch::new();
    let count = scratch.dir().join("runs");
    let run = |arguments: &[&str]| {
        Command::new("/bin/sh")
            .arg("-c")
            .arg(fake_cargo("exit 0"))
            .arg("cargo")
            .args(arguments)
            .env("RECHECK_COUNT", &count)
            .output()
            .expect("sh runs the fake cargo")
            .status
            .code()
    };
    assert_eq!(run(&CARGO_ARGUMENTS), Some(0));
    assert_eq!(
        run(&["test -q", "-p", "pappaya-cli", "--test", "closed_stdout"]),
        Some(101)
    );
    assert_eq!(
        run(&["test", "-q", "-p", "pappaya-cli", "--test", "cli"]),
        Some(101)
    );
}

#[cfg(unix)]
const RECHECK_PATH: &str = "./tools:/usr/bin:/bin";

#[cfg(unix)]
const RERUN_FOLDER: &str = "PAPPAYA_TEST_RERUN_FOLDER";

#[cfg(unix)]
#[test]
fn only_a_new_cargo_invocation_extends_the_deadline() {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    let mut limit = bounded::IdleLimit::new(start, bounded::HANG_BOUND);
    let at = |seconds| start + Duration::from_secs(seconds);
    assert!(!limit.expired(at(59), 2));
    assert!(!limit.expired(at(61), 2));
    assert!(!limit.expired(at(118), 1));
    assert!(limit.expired(at(119), 2));
    assert!(limit.expired(at(120), 3));
}

#[cfg(unix)]
#[test]
#[should_panic(expected = "the child or its output made no progress for 0ns")]
fn a_finished_child_does_not_reopen_an_expired_deadline() {
    let mut child = bounded::started(Command::new("/bin/sh").args(["-c", "exit 0"]));
    assert!(child.wait().expect("the child exits").success());
    bounded::output_with_progress(child, std::time::Duration::ZERO, || 1);
}

#[cfg(unix)]
#[test]
#[should_panic(expected = "the child or its output made no progress for 100ms")]
fn a_child_that_never_finishes_exhausts_its_idle_limit() {
    let child = bounded::started(Command::new("/bin/sh").args(["-c", "exec /bin/sleep 60"]));
    bounded::output_with_progress(child, std::time::Duration::from_millis(100), || 0);
}

#[cfg(unix)]
fn cargo_invocations(count: &Path) -> usize {
    std::fs::metadata(count).map_or(0, |file| file.len() as usize / b"run\n".len())
}

#[cfg(unix)]
fn recheck_output(command: &mut Command, count: &Path, expected: usize) -> Output {
    use std::process::Stdio;
    let child = bounded::started(
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    );
    bounded::output_with_progress(child, bounded::HANG_BOUND, || {
        cargo_invocations(count).min(expected)
    })
}

#[cfg(unix)]
fn recheck(runs: usize, cargo: &str, failing: &[&str]) -> Recheck {
    let scratch = Scratch::new();
    let rerun = std::env::var_os(RERUN_FOLDER);
    let count = if let Some(working) = &rerun {
        assert_eq!(scratch.dir().parent(), Some(Path::new(working)));
        Path::new(working).join("cargo-runs")
    } else {
        scratch.dir().join("cargo-runs")
    };
    let before = cargo_invocations(&count);
    let base = scratch
        .dir()
        .join("colon:and\nnewline")
        .join("it's \"quoted\" $HOME \\c");
    let tools = base.join("tools");
    let temporary = base.join("tmp");
    std::fs::create_dir_all(&tools).expect("tools folder");
    std::fs::create_dir_all(&temporary).expect("temporary folder");
    let mut fakes = vec![
        ("cargo".to_string(), fake_cargo(cargo)),
        (
            "mktemp".to_string(),
            "#!/bin/sh\nmkdir \"$RECHECK_TMP/recheck\" && printf '%s\\n' \"$RECHECK_TMP/recheck\"\n"
                .to_string(),
        ),
    ];
    fakes.extend(
        ["seq"]
            .iter()
            .chain(failing)
            .map(|tool| (tool.to_string(), "#!/bin/sh\nexit 1\n".to_string())),
    );
    for (name, script) in fakes {
        executable::write(&tools.join(name), &script);
    }
    let block = recheck_block().replace("runs=500", &format!("runs={runs}"));
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", &block])
        .current_dir(&base)
        .env("RECHECK_COUNT", &count)
        .env("RECHECK_TMP", &temporary)
        .env("PATH", RECHECK_PATH);
    let out = if rerun.is_some() {
        command.output().expect("sh runs the recheck block")
    } else {
        recheck_output(&mut command, &count, runs)
    };
    let cargo_runs = std::fs::read_to_string(&count)
        .map(|runs| runs.lines().count())
        .unwrap_or(0)
        .checked_sub(before)
        .expect("the count only grows");
    let left_behind = walk(&temporary);
    let first_log = temporary.join("recheck").join("run-1.log");
    let first_log_text = std::fs::read_to_string(&first_log).ok();
    Recheck {
        status: out.status.code(),
        stdout: text(&out.stdout),
        cargo_runs,
        left_behind,
        first_log,
        first_log_text,
    }
}

#[cfg(unix)]
fn walk(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |entries| {
        entries
            .map(|entry| entry.expect("an entry").path())
            .map(|path| 1 + if path.is_dir() { walk(&path) } else { 0 })
            .sum()
    })
}

#[cfg(unix)]
#[test]
fn the_recheck_block_exits_1_on_every_failure_and_0_only_after_every_run_and_cleanup() {
    let passing = format!("echo '{SUMMARY} 0 measured; 0 filtered out; finished in 0.01s'");
    let full = recheck(500, &passing, &[]);
    assert_eq!(full.status, Some(0), "{}", full.stdout);
    assert_eq!(full.stdout, "500 of 500 runs passed\n");
    assert_eq!((full.cargo_runs, full.left_behind), (500, 0));
    let none = recheck(0, &passing, &[]);
    assert_eq!(none.status, Some(1));
    assert_eq!(none.stdout, "no run completed\n");
    assert_eq!(none.cargo_runs, 0);
    let failed = recheck(500, "echo boom; exit 101", &[]);
    assert_eq!(failed.status, Some(1));
    assert!(failed.stdout.starts_with("boom\n"), "{}", failed.stdout);
    assert!(failed.reports_the_first_log(), "{}", failed.stdout);
    assert_eq!((failed.cargo_runs, failed.left_behind), (1, 2));
    assert_eq!(failed.first_log_text.as_deref(), Some("boom\n"));
    let summary_but_failed = recheck(500, &format!("{passing}; exit 101"), &[]);
    assert_eq!(summary_but_failed.status, Some(1));
    assert!(
        summary_but_failed.reports_the_first_log(),
        "{}",
        summary_but_failed.stdout
    );
    assert_eq!(summary_but_failed.cargo_runs, 1);
    assert!(
        summary_but_failed
            .first_log_text
            .as_deref()
            .is_some_and(|log| log.starts_with(SUMMARY)),
        "{:?}",
        summary_but_failed.first_log_text
    );
    let empty = recheck(
        500,
        "echo 'test result: ok. 0 passed; 0 failed; 0 ignored;'",
        &[],
    );
    assert_eq!(empty.status, Some(1));
    assert!(
        empty.stdout.contains("run 1 failed after 0 passed"),
        "{}",
        empty.stdout
    );
    assert_eq!(empty.cargo_runs, 1);
    let log_kept = recheck(500, &passing, &["rm"]);
    assert_eq!(log_kept.status, Some(1), "{}", log_kept.stdout);
    assert_eq!(
        log_kept.stdout,
        format!(
            "could not remove {}; the folder {} is kept\n",
            log_kept.first_log.display(),
            log_kept.folder().display()
        )
    );
    assert_eq!((log_kept.cargo_runs, log_kept.left_behind), (1, 2));
    let folder_kept = recheck(500, &passing, &["rmdir"]);
    assert_eq!(folder_kept.status, Some(1), "{}", folder_kept.stdout);
    assert_eq!(
        folder_kept.stdout,
        format!(
            "could not remove {}; 500 of 500 runs completed\n",
            folder_kept.folder().display()
        )
    );
    assert_eq!((folder_kept.cargo_runs, folder_kept.left_behind), (500, 1));
}

#[cfg(unix)]
fn up_to_the_root(folder: &std::path::Path) -> String {
    "../".repeat(folder.components().count() - 1)
}

#[cfg(unix)]
#[test]
fn the_recheck_fixture_runs_the_same_under_a_relative_path_and_temporary_folder() {
    let scratch = Scratch::new();
    let working = scratch.dir().canonicalize().expect("the working folder");
    let up = up_to_the_root(&working);
    let relative_path = format!("{up}usr/bin:{up}bin");
    let entries: Vec<&str> = relative_path.split(':').collect();
    assert_eq!(entries.len(), 2, "{relative_path}");
    for (entry, system) in entries.into_iter().zip(["/usr/bin", "/bin"]) {
        assert!(!entry.starts_with('/'), "{entry}");
        let reached = working.join(entry).canonicalize();
        let wanted = std::path::Path::new(system)
            .canonicalize()
            .expect("a system folder");
        assert_eq!(reached.ok(), Some(wanted), "{entry}");
    }
    const EXPECTED_CALLS: usize = 500 + 4 + 500;
    let count = working.join("cargo-runs");
    let out = recheck_output(
        Command::new(std::env::current_exe().expect("this test binary"))
            .args([
                "--exact",
                "the_recheck_block_exits_1_on_every_failure_and_0_only_after_every_run_and_cleanup",
            ])
            .current_dir(&working)
            .env("PATH", &relative_path)
            .env("TMPDIR", ".")
            .env(RERUN_FOLDER, &working),
        &count,
        EXPECTED_CALLS,
    );
    assert!(out.status.success(), "{}", shown(&out));
    assert_eq!(cargo_invocations(&count), EXPECTED_CALLS);
    assert!(text(&out.stdout).contains(SUMMARY), "{}", shown(&out));
}

#[cfg(unix)]
#[test]
fn a_file_name_reaches_the_terminal_with_its_controls_shown() {
    let scratch = Scratch::new();
    let name = "b\u{7}\u{202e}.papx";
    scratch.file(name, "function main() { let x: Int = \"a\"; }\n");
    let out = command::pappaya()
        .current_dir(scratch.dir())
        .args(["check", name])
        .output()
        .expect("pappaya runs");
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    assert!(
        stderr.starts_with("b\u{2407}\u{fffd}.papx:1:32: E0100 (R1) "),
        "{stderr:?}"
    );
    assert!(
        !stderr.contains('\u{7}') && !stderr.contains('\u{202e}'),
        "{stderr:?}"
    );
    let missing = Command::new(env!("CARGO_BIN_EXE_pappaya"))
        .current_dir(scratch.dir())
        .args(["check", "m\nfake.papx"])
        .output()
        .expect("pappaya runs");
    let stderr = text(&missing.stderr);
    assert_eq!(missing.status.code(), Some(66), "{stderr}");
    assert!(
        stderr.starts_with("pappaya: cannot read m\u{240a}fake.papx: "),
        "{stderr:?}"
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr:?}");
}

#[test]
fn a_usage_error_shows_the_controls_of_the_words_it_quotes() {
    let with_options =
        "\n\nUsage: pappaya check [OPTIONS] <FILE>\n\nFor more information, try '--help'.\n";
    let cases = [
        (
            "--x\ny=z",
            "error: unexpected argument '--x\u{240a}y' found\n\n  tip: to pass '--x\u{240a}y' as a value, use '-- --x\u{240a}y'\n\nUsage: pappaya check <FILE>\n\nFor more information, try '--help'.\n".to_string(),
        ),
        ("\n", format!("error: unexpected argument '\u{240a}' found{with_options}")),
        ("x\u{202e}", format!("error: unexpected argument 'x\u{fffd}' found{with_options}")),
        (
            "y\nG0001 z",
            format!("error: unexpected argument 'y\u{240a}G0001 z' found{with_options}"),
        ),
    ];
    for (argument, wanted) in cases {
        let out = pappaya(&["check", "q.pap", argument]);
        assert_eq!(out.status.code(), Some(64), "{argument:?}");
        assert_eq!(text(&out.stderr), wanted, "{argument:?}");
        assert!(out.stdout.is_empty(), "{argument:?}");
    }
}
