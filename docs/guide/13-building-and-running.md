# Building and running

The `pappaya` command checks, runs and builds programs written in exact English (`.pap`) or strict Pappaya (`.papx`). This chapter uses strict programs. For a native build from English, see [chapter 2](02-building-a-binary.md).

## Checking

`pappaya check example.papx` reads the program and checks it, without running it. A program that passes is met with silence.

```papx
function main(out: Stdout) {
    print(out, "Hello.");
}
```

It is run with:

```command
pappaya check example.papx
```

It exits with status:

```status
0
```

Nothing is printed, and the status is 0. The program's own `print` did not run.

A program that fails the check gets every problem the checker finds, in reading order, and status 3.

```papx
function main(out: Stdout) {
    let sold = 3;
    sold = 5;
    print(out, to_string(sold));
}
```

It is run with:

```command
pappaya check example.papx
```

It writes to standard error:

```stderr
example.papx:3:5: E0200 (R4) `sold` is declared with `let` and cannot change; declare it with `var`
  |
3 |     sold = 5;
  |     ^^^^
  = fix: declare `sold` with `var`

```

It exits with status:

```status
3
```

## Checking for a program

`pappaya check --json example.papx` writes the same problems as JSON on standard output, for an editor or an AI agent to read. Each problem has its code, its rule, its message and its place. When the fix is mechanical, it also has the exact edit to make.

```papx
function main(out: Stdout) {
    let sold = 3;
    sold = 5;
    print(out, to_string(sold));
}
```

It is run with:

```command
pappaya check --json example.papx
```

It prints:

```stdout
{"diagnostics":[{"code":"E0200","fix":{"edits":[{"replacement":"var","span":{"col":5,"end_col":8,"end_line":2,"line":2}}],"message":"declare `sold` with `var`"},"message":"`sold` is declared with `let` and cannot change; declare it with `var`","rule":"R4","span":{"col":5,"end_col":9,"end_line":3,"line":3}}]}
```

It exits with status:

```status
3
```

The edit replaces line 2, columns 5 to 8, which hold `let`, with `var`. Columns count characters, and the end column is the first one after the span.

## Running

`pappaya run example.papx` checks the program and then runs it. Any words after the file name go to the program, as its `List[String]` argument.

```papx
function main(args: List[String], out: Stdout) {
    print(out, "Packing: " + join(args, ", "));
}
```

It is run with these arguments:

```args
tent
stove
```

It prints:

```stdout
Packing: tent, stove
```

It exits with status:

```status
0
```

A program that fails the check never runs: `run` reports the problems as `check` does, with status 3. On a strict page, every example that does not name `check` is run with `pappaya run example.papx`, followed by the arguments the page gives, if any. An English page's examples are saved as `example.pap`, and each is checked, run or built with the command the page shows.

## Building

`pappaya build example.papx` checks the program, turns it into Rust and builds one native executable with `rustc`. It runs only the release of `rustc` that your copy of Pappaya was made for, installed by rustup, from rustup's own folder (`RUSTUP_HOME`, or `.rustup` in your home folder), and never a `rustc` or `rustup` that `PATH` or `RUSTC` names; when that release is missing, the command stops with status 69 and names the `rustup toolchain install` command that adds it. It also stops with status 69, running no `rustc`, when `RUSTUP_HOME` names a folder inside the program's folder or inside the git checkout that holds the program, since a toolchain there could have come with the program; the message names both folders. rustup's own default, `.rustup` in your home folder, is never refused this way. `--allow-other-rustc` builds with the `rustc` that `RUSTC` names, or else the first on `PATH` that you can run, and says which one it ran and its release. The executable is named after the file, `example` here, in the current folder. If a file already has that name, the command stops with status 64. Use `-o` to name a file to create or replace. Give `--emit-rust` a fresh folder because it can replace the generated Rust files `program.rs` and `main.rs` and the source map `program.map`. A program that fails the check is not built, and the command ends with status 3, as `check` does.

`build` takes an exact English `.pap` file as well, and a folder program: `pappaya build shop`, for a folder `shop` holding `main.pap`, writes the executable `shop` inside that folder. A folder with no name of its own, such as `/`, or whose name ends in `.pap` or `.papx`, needs `-o`. Building for other machines, such as the Jetson Orin board or an Intel laptop, is coming later.

### Reading a source map

When you build `examples/word-count.papx` with `--emit-rust`, the map pairs each generated Rust line with a span in the original program. For example, `10 6:15-6:32` points from Rust line 10 to line 6 of the program, from column 15 up to column 32.

| Source map line |
|---|
| `pappaya source map 1` |
| `source examples/word-count.papx` |
| `5 1:10-1:14` |
| `6 2:17-2:18` |
| `7 3:17-3:18` |
| `8 4:19-4:23` |
| `9 5:11-5:18` |
| `10 6:15-6:32` |
| `11 7:13-10:14` |
| `12 8:25-8:34` |
| `13 9:25-9:55` |
| `15 11:13-13:14` |
| `16 12:27-12:32` |
| `20 16:5-16:45` |
| `21 17:5-17:45` |
| `22 18:12-18:18` |
| `25 1:10-1:14` |

## Formatting strict programs

Use `pappaya fmt --check examples` to see a diff without writing files. To apply the changes, run `pappaya fmt examples`. For an editor, pipe a program into `pappaya fmt --stdin` and read the formatted text on standard output.

### Style 1

- **4 spaces, LF line ends, one final newline.** Each nested block adds four spaces. The formatter removes trailing spaces.
- **Lines up to 100 columns.** A token that cannot be broken may take a line past that width.

### Guarantees

The formatter parses its output and compares the two syntax trees, ignoring source positions. A failed comparison leaves that file alone. Each replacement uses a temporary file in the same folder. If a later file fails, earlier changes stand. Use a separate working copy when another process could be writing to the same file.

**Exit codes.** 0 done; 1 `--check` found files to format; 3 a file does not parse, including a comment; 64 a file lacks the `.papx` extension; 66 unreadable input, a folder that cannot be listed or a path that is not a regular file; 70 formatter bug; 73 unwritable file or folder; 74 the report could not be written to standard output or standard error.

### Repository checks

The formatter tests check idempotence on all 333 strict programs in `conformance`, `examples` and `spec/english-conformance` that parse (the other 29 are cases the parser must refuse). They also exercise 3,000 mutated programs on every `cargo test`. Of the 3,000 mutants, 449 parse and are formatted, 315 of them unlike any seed program.

A check would change 59 of 267 conformance programs, 1 of 3 examples and 62 of 92 strict programs in the English cases. In the formatted copy, of the 4 changed programs that have an `at:` position, formatting moves 1, which is left out (its code is still checked), and the other 3 still pass with theirs.

The full command, `pappaya fmt --check conformance examples spec/english-conformance`, exits 3 today: besides the diffs of the 122 programs it would change, it reports the 29 programs the parser must refuse. The 17 strict programs that the lexer itself refuses have no tokens to compare with the editor grammar.

When reading diagnostics, remember that `check` counts a column in Unicode scalar values and VS Code in UTF-16 code units. In `function main() { let s = "🦀a` and a line end, the line ends at column 30 for `check` and 31 for VS Code. The lexer reports P0002 at its opening quote (1:27). The editor only ends the string scope at the line end.

## Docs to code

These tests check the command reference and the formatter guarantees.

| Claim | Doc | Code | Test |
|---|---|---|---|
| Every command and flag the docs name exists, and each is in the source README | this chapter, the folders' READMEs | `src/main.rs` | `tests/docs.rs` |
| The exit codes listed are the code's constants, each with its meaning | this chapter (Exit codes), `crates/pappaya-cli/README.md` | `src/commands.rs`, `src/fmt.rs` | `tests/docs.rs` |
| 4 spaces and 100 columns are `INDENT` and `WIDTH` | this chapter (Style 1) | `pappaya-syntax/src/layout.rs` | `tests/docs.rs` |
| A line passes 100 columns only where no break is left, for the listed reasons, an empty pair of brackets written whole among them; only an empty parameter list can break | this chapter (Style 1), `pappaya-syntax/src/README.md` | `pappaya-syntax/src/format.rs` | `tests/format.rs` (`a_signature_with_no_parameters_breaks_before_a_long_return_type`, `an_empty_pair_of_brackets_is_written_whole_even_past_the_width`, `repository_programs_pass_the_width_only_where_no_break_is_left`) |
| Every run compares trees, positions aside, and a different or unparseable result is refused; a refusal exits 70 with the file untouched | this chapter (Guarantees) | `pappaya-syntax/src/format.rs` (`same_program`), `pappaya-syntax/src/shape.rs`, `pappaya-cli/src/fmt.rs` | `tests/format.rs` (`the_guard_refuses_*`, `shape_erases_every_span_and_nothing_else`), `src/fmt.rs` unit test |
| 3,000 mutated programs is the fuzz default; 449 are formatted, 315 unlike any seed; zero cases is refused | this chapter (Guarantees) | `tests/fuzzing/mod.rs` | `tests/docs.rs`, `tests/fuzz.rs` |
| 333 programs parse and 29 are refused; 59 of 267, 1 of 3 and 62 of 92 would change; of 4 changed programs with `at:`, 1 moves | this chapter | `pappaya-syntax/src/format.rs` | `tests/fmt.rs` |
| The proposed gate command exits 3 today with 122 diffs and 29 refusals | this chapter (Repository checks) | `src/fmt.rs` | `tests/docs.rs` |
| A comment is the same P0009 from `check`, `run`, `fmt` and `fmt --stdin` | `pappaya-cli/src/README.md` | `pappaya-syntax/src/lexer.rs` | `tests/fmt.rs` |
| `--check` prints a diff and exits 1; for file operands, its patch to a pipe is plain, also under `CLICOLOR_FORCE`, with a tab before `(formatted)`; for file operands, the patch replays with `git apply -p0` when every path in the emitted diff is relative and has no `.`, `..` or symbolic-link component, and other patch tools are not supported; `--stdin --check` prints a display diff labelled `<standard input>`, which is not meant to be applied; a patch to a pipe that empties a file starts with `diff --git NAME NAME`, so it replays as a change, not a deletion; on a terminal, and for `--stdin --check` wherever it goes, it is a display diff, coloured under the colour policy, so `CLICOLOR_FORCE` colours `--stdin --check` on a pipe, showing C0 control characters and DEL as their pictures (a tab as `␉`, ESC as `␛`, a carriage return as `␍`, a newline in a file name as `␊`), a C1 control (U+0080–U+009F) as its code point written `<U+0085>`, U+2028 and U+2029 as `␤` and `¶`, and every format character (General_Category Cf) and default-ignorable character (Default_Ignorable_Code_Point, such as U+200E, U+034F, U+115F, U+180B and U+3164) as `�`, except four (U+200C, U+200D, U+FE0E and U+FE0F stay as they are, since scripts and emoji sequences such as `woman technologist` and `smiling face` need them), its rows split from the source where `check` ends a line (at a newline, a CRLF or a lone CR), so a CR that ended a source line shows as `␍` at the end of its row, and every row written ending in a newline (LF), a space before `(formatted)` and no `diff --git` line, so for a file holding one CR its first line is `--- NAME` where the pipe's is `diff --git NAME NAME` | this chapter, `pappaya-cli/src/README.md` | `src/fmt.rs`, `src/diff.rs` | `tests/fmt.rs`, `tests/diff.rs` |
| A file that changes is replaced whole by renaming a synced temporary file over it, with its permission bits, its extended attributes on macOS and Linux (on Linux not a file capability), and on macOS its resource fork and whole access control list, inherited entries included, the owner and group not guaranteed, the metadata copied through the open file and never by name; a link named on the command line stays a link | this chapter, `pappaya-cli/src/README.md` (its `src/rewrite.rs` row) | `src/rewrite.rs` (`Source::replace`, `temporary_file`) | `tests/rewrite.rs`, `tests/fmt.rs`, `src/rewrite.rs` |
| On any error the file is left as it was and the temporary file is removed, or named if it cannot be; this holds under a file-size limit with either `SIGXFSZ` setting; elsewhere a limit ends `pappaya` by the signal, unless the shell ignores it, when `--check` and `--stdin` exit 74 | this chapter, `pappaya-cli/src/README.md` | `src/rewrite.rs` (`past_a_file_size_limit`, `abandoned`) | `tests/fmt.rs`, `tests/rewrite.rs`, `tests/cli.rs` (`run` and `check --json`) |
| The search follows no symbolic link to a file or a folder; a file named with a trailing `/` or `/.` is refused; another hard link to a replaced file keeps the old text, and a plain run over a folder formats every name | this chapter, `pappaya-cli/src/README.md` | `src/fmt.rs` (`search`), `src/rewrite.rs` (`open`) | `tests/rewrite.rs`, `tests/fmt.rs` |
| `--check` needs no write access, also on a read-only volume and in a folder that can only be searched; a plain run writes only a file that changes | this chapter | `src/rewrite.rs` (`open`), `src/fmt.rs` (`act_on`) | `tests/fmt.rs` (a read-only disk image on macOS), `tests/rewrite.rs` |
| In `--check`, a file reached twice, hard links included, gets one diff | this chapter | `src/fmt.rs` (`format_file`), `src/rewrite.rs` (`Identity`) | `tests/fmt.rs` |
| Standard input that cannot be read exits 66 | this chapter, `pappaya-interp/src/README.md` | `pappaya-interp/src/host.rs` (`standard_input`) | `tests/fmt.rs` |
| A file name or a conformance failure's reason never splits a report line, a tab, U+2028 or U+2029 in either shown as a picture; a diff header on a terminal shows the same pictures, and a diff header to a pipe quotes the name as Git does, each header one line | `pappaya-cli/src/README.md` | `src/report.rs` (`shown_path`, `on_one_line`), `src/diff.rs` (`header_name`, `quoted_name`) | `tests/fmt.rs`, `tests/cli.rs`, `tests/diff.rs` |
| Each token kind has its scope and each name exactly one; the 17 programs the lexer refuses are named; quoted keywords are errors; the constant form opens with `The` | `editors/vscode/syntaxes/README.md` | `editors/vscode/syntaxes/*.json` | `tests/grammar.rs` |
| Each README names every file in its folder, every file a table lists is there, and every top-level folder is governed or excluded with its issue | `CONTRIBUTING.md` | none | `tests/repo_rules.rs` |
