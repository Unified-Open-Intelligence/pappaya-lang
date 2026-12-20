# examples

Small Pappaya programs that do a real job on real input, through the handles of spec R18, and end with the exit status of R19: three in strict code (`.papx`) and eight in exact English (`.pap`). `crates/pappaya-cli/tests/examples.rs` runs each one with the `pappaya` binary on the files in `data` and checks its output and status; each English one is also built, and the program it makes must do the same from a fresh copy of this folder, leaving the same files. Run one by hand from this folder:

```bash
cargo run -q -p pappaya-cli -- run word-count.pap < data/poem.txt
```

A passing run of `word-count.pap` on `data/poem.txt` checks the line and word counts for that poem.
It cannot establish how the program handles every possible input. The case for invalid UTF-8 uses its own fixture.

| File | What it does |
|---|---|
| `word-count.pap` | Counts lines and words on standard input. Try `data/poem.txt` for five lines and fourteen words. Invalid UTF-8 gives status 1. |
| `csv-total.pap` | Sums a whole-number column. With `data/sales.csv units` the total is 42. Missing files, quoted cells and invalid numbers give status 1. |
| `validate.pap` | Checks the columns and rows in a file of people. With `data/people-bad.csv` it names the four bad rows and exits with status 1. |
| `word-count.papx` | Reads standard input line by line and prints the number of lines and words. Input that is not UTF-8 ends it with `error: IoError.NotText("standard input")` and status 1. |
| `csv-total.papx` | `csv-total.papx FILE COLUMN`: reads a CSV file whose first row names the columns and prints the total of the named column, a whole number in each row. A missing file, an unknown column, a quoted cell, a cell that is not a whole number or a missing argument ends it with a one-line `error:` and status 1. |
| `validate.papx` | `validate.papx FILE`: checks a CSV file of people (`name,email,age`): three cells, a name, an email with `@`, an age from 0 to 150. The first row must be that header, or it stops with `error:` and status 1. It prints each bad row to standard error as `FILE:LINE: problem` and ends with `error: FILE: N of M rows invalid` and status 1, or prints that every row is valid. |
| `rename.pap` | `rename.pap OLD NEW`: renames the file OLD to NEW and prints `renamed OLD to NEW`. It never replaces a file: when NEW exists it ends with `error: NEW already exists` and status 1, and both files are unchanged. That message comes only once OLD has passed its own checks, since the first failure that applies is the one reported: a missing OLD ends with `error: OLD is missing`, and an OLD that is not a regular file, like any other failure, with `error: cannot rename OLD`. A NEW whose folder does not exist ends with `error: NEW is missing`, since the program reports every missing path the same way. Any other number of arguments ends with `error: give two file names`. |
| `csv-header.pap` | `csv-header.pap FILE`: prints the column names of the first row of a CSV file, numbered from 1, as `1. name`, one per line. A file it cannot read ends it with `error: cannot read FILE`; any other number of arguments with `error: give one file name`. |
| `reverse-words.pap` | Prints each line of standard input with its words in reverse order, one space between them. The empty piece after the last line end is not a line, so it prints nothing for it. |
| `initials.pap` | `initials.pap WORD...`: prints the first character of each argument, joined with no space; an empty argument adds nothing. |
| `times-table.pap` | `times-table.pap N` prints `N x 1 = …` through `N x 10 = …`. Each product must fit in a signed 64-bit whole number. With `9223372036854775807` it prints the first row, then stops at the second product with `R0001` and status 2. Invalid numbers give `error: not a number: N`. A missing or extra argument gives `error: give one number`. |
| `data` | The input the tests run these programs on. |

Both versions of the total and validation programs split on commas only. For example, a quoted cell ends `csv-total.papx` with `error: row N: quoted cells are not supported` rather than a wrong total, and `validate.papx` reports it as a bad row. A file that starts with a UTF-8 byte order mark does not match its header. There are no modules yet, so `csv-total.papx` and `validate.papx` each carry their own `describe`, which turns an `IoError` into a sentence.

The programs and data in this folder are licensed under MIT No Attribution (`LICENSE-MIT-0` at the repository root), so they can be copied into any project with no conditions. Pappaya's examples, templates and starter projects are under the same licence, which today means the files in `examples/`, `.github/ISSUE_TEMPLATE/` and `.github/pull_request_template.md`. The Pappaya skill in `docs/agents/skill/SKILL.md` is also under MIT-0. The rest of the repository is under Apache-2.0.

## What runs today

Hello world, in `hello.pap`:

```text
Say "Hello, world".
```

`pappaya run` checks it and runs it on the interpreter:

```bash
pappaya run hello.pap
Hello, world
```

`pappaya build` checks it the same way and writes a native program, `hello`, which then runs:

```bash
pappaya build hello.pap
./hello
Hello, world
```
