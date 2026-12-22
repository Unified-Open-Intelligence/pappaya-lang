# How to write Pappaya

This guide teaches Pappaya by example. Each chapter is short. It shows a program, says what the program does, and explains it in plain words.

For contributors, see the [guide author rules](../../crates/pappaya-cli/tests/README.md#writing-a-guide-page).

## What you are learning

Pappaya is written in English. You write a program in exact English, in a file ending in `.pap`, and the `pappaya` command compiles it to **strict Pappaya**, checks the strict code and runs it. Exact English is defined in `spec/english-v0.md`, a **draft**. An AI that turns freer English into strict Pappaya is planned but not built.

Strict Pappaya is the small, typed code every program becomes, in files ending in `.papx`. The `pappaya` command checks and runs it too, and builds it, a `.pap` file or a folder program into a native executable. Chapters 1 to 11 are written in exact English. The pages listed after them below teach strict Pappaya, as the core specification `spec/pappaya-v0.md` defines it, so that you can read what your English becomes. Where the draft gives the English for a program, the guide shows it under the strict code, marked as draft English. The test checks that it is copied exactly from the spec's case, and that the case's strict code is the program shown.

What is not built yet is on the page [Coming later](coming-later.md).

## How to read a page

Use a new, empty folder for each example. Some programs write files and could replace an existing file. Save the program as `example.pap` on an English page or `example.papx` on a strict page. Add any files the example calls for. Type the command in its `command` block. An English example without a command uses `pappaya run example.pap`. A strict example without that block uses `pappaya run example.papx`, followed by any arguments the example gives.

The blocks under the program show the expected results. For a build, these are the results of running the executable.

Under each program come the blocks that say how it is run and what it does. A short line of prose before each block says the same thing for the reader; the test ignores that line. The first line of the block, after the three backticks, is what the test reads:

| Block | What it holds |
|---|---|
| `papx` | A strict program. Every block after it, up to the next program, belongs to this program's run. A program run twice is shown twice. |
| `pap` | A program in exact English, saved as `example.pap` in a new folder. A page whose programs are `pap` blocks is an English page, and a page may not hold both `pap` and `papx` programs. |
| `stdin` | What the program is given to read. |
| `trace` | A conversation in an English program. It replaces all three stream blocks. Wait for the first prompt. Type each `in` line without its label and press Enter. Lines marked `out` go to standard output and lines marked `err` go to standard error. |
| `args` | The arguments after the file name, one on each line. |
| `command` | On a strict page, either `pappaya check example.papx` or `pappaya check --json example.papx`, exactly: the example is checked, not run, so it is given no arguments and no standard input, and without this block the program is run with `pappaya run example.papx` and its arguments. On an English page, exactly one of `pappaya check example.pap`, `pappaya check --json example.pap`, `pappaya run example.pap`, `pappaya explain example.pap`, `pappaya build example.pap` or `pappaya build example.pap -o NAME`; under a `check` form or `explain` it is given no arguments and no standard input. |
| `file NAME` | A file that is there before the program runs. |
| `stdout` | What is written to standard output. Without this block or a trace, nothing is. |
| `stderr` | What is written to standard error. Without this block or a trace, nothing is. |
| `file-after NAME` | A file as the program leaves it. Every file a run leaves is shown, apart from the program's own file and files the program did not change. |
| `status` | The exit status, one number. Every run has exactly one, and it comes after the run's other blocks. |
| `pap CASE` | On a strict page, the draft exact English for the same program, copied from the spec case `CASE`. It may come after the status. |

In a trace the test waits for all earlier `out` and `err` lines on their own streams before sending each `in` line. It closes the input after the last answer. Between answers, order matters within each stream. The two streams can arrive in either order.

Every example on an English page goes through the whole path from English to a binary. `pappaya check example.pap` must pass. The program runs with `pappaya run example.pap` in one new folder. `pappaya explain example.pap` says it back in another: it must exit 0 with nothing on standard error, and what it prints, saved as `said.pap`, must pass `pappaya check said.pap` and map to the same strict code as the example. It is built once, in a second new folder that holds the program and the files the example gives: with `pappaya build example.pap -o NAME` when the `command` block shows that form, and otherwise with `pappaya build example.pap`. Before anything runs there, the build must have left exactly one new file, the binary, `NAME` or `example`, a regular file, and changed none of the files it was given; the binary then runs in that same folder. The run and the binary must each match the blocks: standard output, standard error, status and the bytes of every file left, the binary aside. On macOS and Linux, when a `command` block builds the program, the program is not refused, the build exits with status 0 and the binary has been launched in its build folder and its run read, the binary then also runs from a clean folder. It is copied alone, with the files the example gives, into a new folder outside the repository and run there under `env -i`, with only these set: a new, empty home folder and temporary folder, and a `PATH` that names one more new folder, which holds only a link named `sh` to `/bin/sh`. Before it runs, the test makes sure that `sh` can be found on that path and neither `rustc` nor `pappaya` can. There it must match the blocks too, its folder without the program's file. A `command` block adds checks and never replaces this path. For `run` and the two `build` forms, the blocks still describe the program's run and the command is run as written; `pappaya build example.pap -o NAME` is the path's one build, so it must leave only `NAME`, and that is the binary that runs. For `pappaya check example.pap`, the blocks describe what check itself prints. For `pappaya check --json example.pap`, they describe that report, and plain `pappaya check example.pap` still runs as the path's check. For `pappaya explain example.pap`, they describe the say-back that explain prints; explain must still exit 0 with nothing on standard error and its files unchanged, and the say-back must still pass `pappaya check said.pap` and map to the same strict code. Under either `check` form and under `explain`, the run and the binary must agree with each other on standard output, standard error, status and every byte of every file they leave. A program whose status is 3 is refused: `check`, `run`, `explain` and `build` must each give the standard error the blocks show and exit with 3, and `build` leaves its folder as it found it. Under `pappaya check --json example.pap`, which reports on standard output, `run`, `explain` and `build` must give what plain `pappaya check example.pap` gives.

`no-newline` after `stdin`, `file NAME`, `stdout`, `stderr` or `file-after NAME` means the text is the block without its last line end. The test refuses any other kind of block, a code block that is indented, in a quote or a list, or fenced with `~~~`, and any raw HTML, so no code block on a page goes unread.

The exit status tells you how a run ended:

| Status | Meaning |
|---|---|
| 0 | The program finished. |
| 1 | `main` gave back an error (`Err`). |
| 2 | The program stopped at run time, for example on a list position that does not exist. |
| 3 | The checker refused the program, so it never ran. |

## Chapters

Read the chapters in exact English first, in this order:

1. [A first program](01-a-first-program.md)
2. [Building a binary you can hand to someone else](02-building-a-binary.md)
3. [Values and names](03-values-and-names.md)
4. [If and otherwise](04-if-and-otherwise.md)
5. [Loops](05-loops.md)
6. [Functions](06-functions.md)
7. [Records and choices](07-records-and-choices.md)
8. [Lists](08-lists.md)
9. [Input and output](09-input-and-output.md)
10. [Files](10-files.md)
11. [Errors](11-errors.md)

Then the pages on strict Pappaya, the code your English becomes:

1. [Values and names](01-values-and-names.md)
2. [If and else](02-if-and-else.md)
3. [Loops](03-loops.md)
4. [Functions](04-functions.md)
5. [Records and choices](05-records-and-choices.md)
6. [Match](06-match.md)
7. [Lists](07-lists.md)
8. [Errors and Result](08-errors-and-result.md)
9. [Maths with Int and Float](09-maths.md)
10. [Classic algorithms](10-algorithms.md)
11. [Input and output](11-input-and-output.md)
12. [Files](12-files.md)
13. [Building and running](13-building-and-running.md)

Last comes [Coming later](coming-later.md).

This reading order is not the order of the file names. The test reads every page in filename order, so it reads `01-values-and-names.md` between the first two English chapters, `02-building-a-binary.md` before `02-if-and-else.md`, `03-loops.md` before `03-values-and-names.md`, `04-functions.md` before `04-if-and-otherwise.md`, and `05-loops.md` before `05-records-and-choices.md`.
