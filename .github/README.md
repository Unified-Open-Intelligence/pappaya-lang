<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="/brand/Pappaya-Prompt-White.svg">
    <img src="/brand/Pappaya-Prompt-Transparent.svg" alt="Pappaya" width="96">
  </picture>

  <h1>Pappaya™</h1>

  <p><strong>A programming language you write in English, compiled to strict code that is checked before it runs.</strong></p>

[One-minute demo](#one-minute-demo) | [A first look](#a-first-look) | [Install](#installing-from-source) | [Specification](/spec/pappaya-v0.md) | [Examples](/examples/README.md) | [Contributing](/CONTRIBUTING.md)

</div>

Write a `.pap` file yourself or ask an [AI agent](/docs/agents/README.md) to draft one after a chat. Today the `pappaya` command checks the exact English you save, reads it back and builds a native executable through Rust. The compiler uses no AI.

> [!WARNING]
> This is the source candidate for Pappaya 0.0.1. Build the CLI from source to try it locally.
> Pappaya 0.0.1 is a preview: its syntax, diagnostic codes and say-back may change before 0.1.
> See the [edition policy](/spec/editions-v0.md). There is no public binary download yet.

## One-minute demo

[Run this exercise in your browser](https://pappaya.org/docs#one-minute-demo) or follow the steps below to try the command line.

“A score of 50 or more passes.” The rule gives **49 → fail, 50 → pass, 51 → pass**. Read the draft below. Which score will it get wrong?

With [Pappaya and the pinned Rust compiler](#installing-from-source) ready, save this draft as `draft.pap` in a new, empty folder.

```text
For each score from 49 to 51:
1. If the score is more than 50, say "pass".
1. Otherwise, say "fail".
```

The check succeeds silently. Read the second line of the explanation, then compare the middle result with your prediction.

```console
$ pappaya check draft.pap
$ pappaya explain draft.pap
For each score from 49 to 51 (both ends included and worked out once):
1. If score is more than 50 (50 is not included), say "pass".
1. Otherwise, say "fail".
$ pappaya run draft.pap
fail
fail
pass
```

The draft fails a student who scored exactly 50. Change `more than` to `at least` and save the result as `pass.pap`. Check the boundary again, then build and run the same program as a native executable.

```console
$ pappaya check pass.pap
$ pappaya explain pass.pap
For each score from 49 to 51 (both ends included and worked out once):
1. If score is at least 50 (50 is included), say "pass".
1. Otherwise, say "fail".
$ pappaya run pass.pap
fail
pass
pass
$ pappaya build pass.pap -o verdict
$ ./verdict
fail
pass
pass
```

Both runs now match all three predictions. The checker accepts both programs. Testing 50 tells you which one implements the rule. The `-o` option can replace a file named `verdict`, so use a fresh folder.

Start with [chapter 1](/docs/guide/01-a-first-program.md) or try another [boundary in chapter 4](/docs/guide/04-if-and-otherwise.md). Before running someone else’s program, read [what you can trust](/spec/trust-v0.md) and the [known limits](/spec/known-holes.md).

## Why Pappaya?

- **Written in English.** You write a Pappaya program in exact English, a precise form of English that compiles with no AI, in a `.pap` file, and Pappaya is designed to read every program back in the same English. Exact English is specified in a draft, and `pappaya` checks and runs it.
- **Checked before it runs.** English compiles to strict Pappaya, a small, statically typed language. The checker applies the core specification’s static rules before a program starts. See the [known gaps](/spec/known-holes.md) for limits on what it can catch. Integer overflow, an index out of range, division by zero, a call stack over its limit and output that cannot be written stop a running program, each with its own code.
- **Specified and tested.** Every rule and every error code of the core specification has conformance tests, and the suite fails if one goes untested.

## A first look

This program grades a class from a file of names and scores. It is written in exact English, in `grades.pap`:

```text
# Grades

The pass mark is 50.

To grade using score (number), giving text:
1. If the score is at least 70 (70 is included), give back "merit".
2. If the score is at least the pass mark (the pass mark is included), give back "pass".
3. Give back "fail".

To report using line (text):
1. Let the parts be the result of split words using the line.
2. If the number of items in the parts is 0, stop.
3. If the number of items in the parts is not 2, say "skipped: " followed by the line on standard error.
3. Otherwise:
3.1. Let the name be the item at position 0 in the parts (counting from 0).
3.2. Depending on the number written in (the item at position 1 in the parts (counting from 0)):
3.2.1. If it is some score, say the name followed by ": " followed by the result of grade using score.
3.2.2. If it is no value, say "not a score: " followed by the line on standard error.

# The class

Depending on the contents of the file "scores.txt":
1. If it is success with text:
1.1. For each line in the result of split using text and "\n", report using line.
2. If it is failure with anything, say "cannot read scores.txt" on standard error.
```

Given this `scores.txt`:

```text
Ann 72
Di 55
Bo 40
Cy x
bad
```

Pappaya checks the program, then runs it. A clean check prints nothing:

```console
$ pappaya check grades.pap
$ pappaya run grades.pap
Ann: merit
Di: pass
Bo: fail
not a score: Cy x
skipped: bad
```

The program is the worked case `e16-worked-program` of the draft [exact English](/spec/english-v0.md) specification.

`check` and `run` first compile the English to strict Pappaya, the checked code that runs; no command prints it yet. This is the strict code for `grades.pap`. Saved as `grades.papx`, it checks and runs with the same output. Apart from `main`'s return value and exit status, a program reaches the outside world only through the parameters `main` asks for: handles for standard input, standard output, standard error and the file system, and a `List[String]` that holds its command-line arguments. This one asks for standard output, standard error and the file system.

```text
let PassMark = 50;
function grade(score: Int) -> String {
    if score >= 70 { return "merit"; }
    if score >= PassMark { return "pass"; }
    return "fail";
}
function report(out_0: Stdout, err_0: Stderr, line: String) {
    let parts = split_words(line);
    if len(parts) == 0 { return; }
    if len(parts) != 2 {
        print(err_0, "skipped: " + line);
    } else {
        let name = parts[0];
        match parse_int(parts[1]) {
            Some(score) => { print(out_0, name + ": " + grade(score)); }
            None => { print(err_0, "not a score: " + line); }
        }
    }
}
function main(out_0: Stdout, err_0: Stderr, fs_0: Fs) {
    match read_file(fs_0, "scores.txt") {
        Ok(text) => {
            for line in split(text, "\n") {
                report(out_0, err_0, line);
            }
        }
        Err(_) => { print(err_0, "cannot read scores.txt"); }
    }
}
```

`pappaya build grades.papx` builds this program into one native executable, and a `.pap` file builds the same way; a folder program `F`, holding `main.pap`, builds into `F/F`.

A test shows three built programs running on their own, on macOS on Apple silicon and in a Linux arm64 container. Each is built with a new cache, which is then deleted; its executable is copied alone into an empty folder, with the input file one of them reads beside it, and run there with no Rust and no Pappaya on its path. Each gives the same output, errors, exit status and files as under the interpreter, and the library list otool or ldd prints for it names only the operating system's own libraries. A program built on a Mac is marked to run on macOS 11.0 or later, the pinned Rust release's default, and has been run only on the macOS version of the Mac that built it.

The checker refuses a program before it can run. Here a strict program's `match` misses a case:

```text
enum Reply { Spoken(String), Silent }

function main() {
    let r = Reply.Silent;
    match r {
        Reply.Silent => {
        }
    }
}
```

```console
$ pappaya check missing-option.papx
missing-option.papx:5:5: E0105 (R7) this match does not cover `Reply.Spoken`; add the missing case(s) or a `_` case
  |
5 |     match r {
  |     ^^^^^^^^^

$ echo $?
3
```

Every diagnostic names its code and the rule it enforces: a rule such as `R7` is in the [core specification](/spec/pappaya-v0.md), and a rule such as `E11`, which only English can break, is in [exact English](/spec/english-v0.md). A command line `pappaya` cannot use, such as one with no file name, an unknown option or an existing file that does not end in `.papx` or `.pap`, ends with exit status 64. A file that cannot be read, such as a missing file or one that is not UTF-8, ends with exit status 66, and the message names the file. Neither is a diagnostic, so neither names a code. The programs above come from the specifications' cases. A test reads this README with a Markdown parser and runs each `pappaya` command it finds in a code block or code span in a fresh folder; it fails if a command ends with exit status 64, 66, 70 or 74, panics or does not finish, or if its exit status or standard output is not the one the test lists for it. The strict code is compared with its case as text, and runs with the same output.

## Installing from source

Install Git, [rustup](https://www.rust-lang.org/tools/install) and a system linker. The workspace requires Rust 1.101 or newer. In this checkout, rustup selects [Rust 1.101.0](/rust-toolchain.toml). By default, Pappaya uses that exact release to build native executables.

The local checks run on macOS on Apple silicon and in a Linux arm64 container. A maintainer starts the GitHub workflow for Linux x86_64 before merging a change. Windows is not supported yet.

```bash
git clone https://github.com/Unified-Open-Intelligence/pappaya-lang.git pappaya
cd pappaya
cargo install --locked --path crates/pappaya-cli
pappaya --help
```

For syntax colouring, snippets and tasks, [set up VS Code or Cursor](/editors/README.md).

There is no public installer yet. If you have a private preview, [verify its contents before installing](/ci/preview/README.md).

| Command | What it does |
| --- | --- |
| `pappaya check FILE` | Checks an exact English `.pap` file, a strict `.papx` file or a folder holding `main.pap` and reports any errors. |
| `pappaya run FILE` | Checks a `.pap` file, a `.papx` file or a folder holding `main.pap`, then runs the program. Arguments after the path go to the program. |
| `pappaya build FILE` | Checks a strict `.papx` file, an exact English `.pap` file or a folder holding `main.pap`, then builds it into one native executable with the pinned release of `rustc`, installed by rustup (`--allow-other-rustc` takes `RUSTC`, or else the `rustc` on `PATH`). The default name must be free. A file builds in the current folder under its name without the last extension. A folder builds inside itself under its own name. Use `-o` to name an executable to create or replace. Use a fresh folder for `--emit-rust` because it can replace `program.rs`, `program.map` and `main.rs`. |
| `pappaya explain FILE` | Checks a program, then says it back in exact English: a `.pap` file with its chapter headings, a folder holding `main.pap` file by file, or a strict `.papx` file. For strict input, if the generated English fails to check or reads back as a different program, `explain` prints no program and exits with status 3 (E13.2). |
| `pappaya explain --diff draft.pap pass.pap` | Shows removed and added lines in the two checked explanations. Line numbers start at 1 in each file’s explanation and include chapter headings. Folder files pair by name. A single file pairs with `main.pap`. |
| `pappaya explain E0100` | Explains a diagnostic such as `E0100`. A file or folder with the same name takes priority. |
| `pappaya explain --reach pass.pap` | Adds one sentence under **Outside access** after the explanation. It lists the inputs and handles available to the program. Omit this flag to save the explanation as a program. |
| `pappaya fmt FILE` | Puts a strict program, or every one in a folder, into the one canonical layout, in place; `--check` prints the changes as a diff instead, and `--stdin` formats standard input. |
| `pappaya conformance DIR` | Runs a conformance suite and reports which rules it covers. |

To run the test suite and the conformance suite:

```bash
cargo test --workspace
cargo run -p pappaya-cli -- conformance conformance
```

## Documentation

[Read the full handbook](https://pappaya.org/docs).

| | |
| --- | --- |
| [The guide](/docs/guide/01-a-first-program.md) | How to write Pappaya, by example, from chapter 1. Every program in it is run by a test. |
| [Exact English](/spec/english-v0.md) | The English that programs are written and read back in, and how it maps to strict code. A draft. |
| [What you can trust](/spec/trust-v0.md) | What to read before running a program, which parts the result depends on and where to find the [known gaps](/spec/known-holes.md). |
| [Core specification](/spec/pappaya-v0.md) | Strict Pappaya, the code English compiles to: syntax, types, rules and every error code. The reference for the implementation. |
| [Examples](/examples/README.md) | Small programs that do real work: a word counter, a CSV column total and a file validator. |
| [Conformance suite](/conformance/README.md) | One folder per rule of the specification, each test a program and its expected result. |
| [Implementation](/crates/README.md) | The Rust crates behind the `pappaya` command. |

## Getting help

[Ask a question or report a problem](https://pappaya.org/about) by email at [info@uoi.ai](mailto:info@uoi.ai). Include the version, a small example and the result you expected. Remove personal data and credentials. Use a [draft pull request](/CONTRIBUTING.md) for a proposed change. Report security problems privately as described in [SECURITY.md](/SECURITY.md).

## Contributing

See [CONTRIBUTING.md](/CONTRIBUTING.md). Everyone taking part follows the [code of conduct](/CODE_OF_CONDUCT.md). How the project is run is described in [GOVERNANCE.md](/GOVERNANCE.md).

## Repository layout

| Path | What it holds |
| --- | --- |
| `bench/` | The speed and size baseline: one script, one file per row, the programs it measures and stored results. |
| `crates/` | The implementation: diagnostics, syntax, checker, the resolved program the checker hands the interpreter and the Rust back end, interpreter, the Rust back end and its runtime, and the `pappaya` command. |
| `spec/` | The specification: exact English, with its cases, strict Pappaya, editions and upgrades, what to trust and known gaps. |
| `conformance/` | The conformance suite, one folder per rule. |
| `examples/` | Example programs and their data. |
| `editors/` | [Set up VS Code or Cursor](/editors/README.md) with syntax colouring and snippets for `.pap` and `.papx` files. |
| `docs/` | The programming guide and the agent kit, with its skill and language reference. |
| `brand/` | The logo, icons and social preview image, with the rules for using them. |
| `.github/` | `README.md` mirrors this page. `pull_request_template.md` and `ISSUE_TEMPLATE` provide prompts for a change. `dependabot.yml` configures update proposals. `freshness-exceptions.toml` records blocked versions and the constraints responsible. `workflows` holds CI and a read-only freshness check. |
| `ci/` | The checks a change must pass: the six steps CI and the local gate both run, the list of tests that must pass, the osv-scanner pin and configuration, the read-only freshness check, the fixtures that show the vulnerability scan, the dependency rules and the freshness check failing, and the local gate that runs those steps on macOS and in a Linux container. |
| `README.md` | This file. |
| `LICENSE`, `LICENSE-MIT-0`, `NOTICE`, [`CREDITS.md`](/CREDITS.md) | Licence terms and notices for dependencies, Unicode data and community guidelines. |
| `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `GOVERNANCE.md`, `TRADEMARKS.md` | How to take part, how the project is run, and how to use the name. |
| `.editorconfig` | Editor settings: UTF-8, LF line ends, a final newline, spaces for indentation. |
| `.gitattributes` | Stores text with LF line ends, marks PNG and ICO images, PDFs and `.bin` files as binary, leaves logs as they are, and marks `Cargo.lock` as generated; keeps the one conformance case written with lone carriage returns byte for byte, with no line-end conversion and no whitespace check. |
| `.gitignore` | Files Git leaves out: build output, editor and Python caches, and local settings. |
| `Cargo.toml`, `Cargo.lock` | The Cargo workspace and its locked dependency versions. |
| `rust-toolchain.toml` | The Rust release that builds Pappaya, with `rustfmt` and Clippy; `rustup` installs it. It is also the pin: that release is compiled into `pappaya`, whose `build` command defaults to that release's `rustc`, for the same machine, from the rustup root. |
| `justfile` | The repository's commands for [`just`](https://just.systems): `just check` runs the six steps of `ci/steps.sh` and `just gate` the local gate; `just fmt` formats the code in place (step 1 only checks it), `just clippy` and `just test` run the commands of steps 2 and 3, `just conformance` runs the conformance suite without step 4's count checks, and `just english-cases` writes the count of the English cases by class, `spec/english-conformance/inventory.md`, and the generated cells of that folder's case table again. `just known-holes` regenerates `spec/known-holes.md`. Run `just` alone to list the commands. |

Every folder under `bench/`, `crates/`, `spec/`, `conformance/`, `examples/`, `editors/`, `docs/`, `brand/`, `.github/` and `ci/` has a `README.md` that names and explains each of its entries, and a test checks this.

## License

Pappaya is licensed under the [Apache License, Version 2.0](/LICENSE). Anyone who redistributes Pappaya must keep the [NOTICE](/NOTICE) with it, wherever their third-party notices appear. Examples, templates and starter projects, which today means the files in `examples/`, `.github/ISSUE_TEMPLATE/` and `.github/pull_request_template.md`, are licensed under [MIT No Attribution](/LICENSE-MIT-0), so they can be copied with no conditions. The Pappaya skill in `docs/agents/skill/SKILL.md` is also under MIT-0.

Pappaya is free for any use, including commercial use. The programs you write are yours. Each native executable also links the [Pappaya runtime](/SECURITY.md#scope) and uses the Rust standard library. Unified Open Intelligence will not seek patents on the language, the compiler or the runtime.

## Trademark

The name Pappaya and the Pappaya logo are trademarks of Unified Open Intelligence. See [TRADEMARKS.md](/TRADEMARKS.md) for how you may use them.
