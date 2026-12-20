# bench

Pappaya's speed and size baseline: how long a command takes in milliseconds, how long running code takes in nanoseconds per operation, and how large a built program is in bytes. One script measures every row and writes one results file. It is a measurement on one machine, not a test that passes or fails, so no timing runs in CI. CI does run the correctness tests of the rows and programs here, with the rest of `cargo test`: every row parses and names files that exist, every input file has the SHA-256 its row names, every program checks or, when a `check` row expects a refusal, is refused with that row's status, and each program that a nanosecond row runs prints its check value.

The `rows/check/hello-pap.row` result measures how long `pappaya check` took on `bench/programs/hello.pap` under the recorded conditions.
It cannot tell us how quickly the same machine builds a binary or how fast that binary runs.

| Entry | What it is |
| --- | --- |
| `run` | The script. From any folder it builds release `pappaya` and `pappaya-bench` with `cargo build --locked --release`, then runs `pappaya-bench run` from the repository root, passing its arguments on. |
| `rows` | One file per row, in a folder per command: `native`, `run`, `check`, `build` and `size`. |
| `programs` | The programs the rows measure, in strict Pappaya and in exact English, including the generated 2,000-line program. |
| `rust-twins` | Hand-written Rust programs that do the same work as a native row's program, built by the pinned rustc with the flags `pappaya build` uses, and how to time a row against its twin in interleaved batches, so a row's nanoseconds are set against Rust's. |
| `inputs` | Input files too large for `examples/data`, each named with its SHA-256 by the row that reads it. |
| `probes` | Rows and programs that show the checks catching a measurement that would be wrong. They are not part of a normal run. |
| `results` | One results file per stored run. |

A native row whose name ends in `-pap` measures the exact English twin of the strict program of the native row with the same name before `-pap`, on the same input and command: `native/fib32-pap` runs the program `pappaya build` makes of `bench/programs/fib32.pap`, which maps to the same strict code as `bench/programs/fib32.papx`, the program of `native/fib32`. Its build rows, such as `build/fib32-pap-cold` and `build/fib32-pap-warm`, time `pappaya build` itself on the `.pap` file: reading the English, mapping it to strict code, checking that code and compiling it, with a cold or a warm cache. `run/hello-pap` and `check/hello-pap` time the English hello world under `pappaya run` and `pappaya check`; `check` has no strict hello row to pair with.

The tool itself is the crate `crates/pappaya-bench`; its tests and `crates/pappaya-cli/tests/bench.rs` check the rows, the programs and the rules below.

## Reporting results

Mark public numbers **preliminary**. Give the row, commit and results file, name the machine and show losses alongside gains. A rejected row has no value to quote. For a claim comparing compilers, use the same source and input, match the build flags and check the outputs. Our [hand-written Rust twins](rust-twins/README.md) compare particular programs written in two languages. They do not establish which compiler is faster.

## Programs held back from tuning

On 19 December 2026 we set aside these four public examples at `6e87ca862f33fc08e7b37d908e38d6f421ce56b4`. They cover argument handling, arithmetic, text and line input. They are excluded from the timing rows and probes. They are public development examples, separate from any agent trial.

| Program | Arguments or standard input | Expected standard output |
| --- | --- | --- |
| `examples/initials.pap` | Three arguments `Ada`, the empty string and `Lovelace` | `AL\n` |
| `examples/times-table.pap` | One argument `7` | Ten lines from `7 x 1 = 7` to `7 x 10 = 70` |
| `examples/reverse-words.pap` | `red blue\n  two   words \n` repeated 1,000 times | `blue red\nwords two\n` repeated 1,000 times |
| `examples/word-count.papx` | The same 2,000 lines | `lines: 2000\nwords: 4000\n` |

Here `\n` means one line feed. Every answer ends with one. Each program exits 0 with empty standard error. `crates/pappaya-cli/tests/bench.rs` checks the answers with the interpreter. On macOS and Linux it also checks each source against its frozen SHA-256 and rejects a byte-for-byte copy in any file-backed row or probe.

Do not time these programs during tuning. After tuning, freeze the baseline and candidate compiler commits before measuring either. Build the four frozen sources with each compiler and the same pinned Rust toolchain. Check the outputs first, then measure whole native processes in milliseconds with the inputs above, following the warm-up, load, noise and rerun rules below. Keep all attempts and publish all four outcomes together. Once the results inform a change, retire this set from independent evaluation.

## Running it

It needs `hyperfine` and `rustc` on `PATH`, and, for the rows that build a program, the pinned Rust toolchain installed by rustup (the release `rust-toolchain.toml` names, added with `rustup toolchain install`), which `pappaya build` runs from the rustup root. It runs from a clean checkout with no other setup.

```console
$ bench/run
$ bench/run --only native/hello --only size/hello
$ bench/run --compare bench/results/2026-12-14-0123abc.txt
$ bench/run --rows bench/probes --out /tmp/probes.txt
$ target/release/pappaya-bench compare OLD.txt NEW.txt
```

A run writes `bench/results/DATE-COMMIT.txt` (DATE in UTC, COMMIT the first seven characters of `git rev-parse HEAD`; `-2`, `-3` and so on are added rather than overwrite a file), unless `--out` names the file. The results file is created, empty, before anything is measured, and only if no file of that name exists: a run never overwrites a file, so `--out` naming the `--compare` file stops the run before it starts and leaves the stored file as it was. `--compare FILE` is read before anything is measured too. The run prints `measuring NAME` to standard error as each row starts, and that row's attempts and value once it settles. `--rows DIR` reads the row files below another folder and may be given more than once; a row name found twice is refused. `--only NAME` measures one row and may be given more than once. `--pappaya PATH` measures another `pappaya` binary and `--hyperfine PATH` times with another `hyperfine`; a relative path is resolved from the folder the run starts in. `pappaya-bench generate LINES` prints the generated program of exactly that many lines.

Each run works in a new folder of its own under the system's temporary folder, named with its process id and a number, made only if no folder of that name exists, and removed when the run ends. `pappaya-bench empty-folder DIR`, which empties a cold build's cache, refuses any folder that is not inside such a run folder.

## A row file

A row is a file `rows/FOLDER/NAME.row`, and its name is `FOLDER/NAME`, such as `native/hello`. Each line is `field: value`; there are no other lines.

| Field | Required | What it says |
| --- | --- | --- |
| `program:` | yes | The program: a path from the repository root (`.papx` or `.pap`); `generated, N lines` for the generated program of N lines, written at run time; `generated, N locals`, written at run time too, for a `main` that declares N locals, `let v0 = 0;` to `let vN-1 = 0;` with N from 1 to 1,000,000, and then reads each once, `v0;` to `vN-1;`, oldest first, so a checker that scanned the locals in scope from the newest for each read would make N comparisons for the first read down to 1 for the last; or `nested negatives, N and M deep` for two exact English programs, `Say the negative of ... 5.` with N and M phrases. |
| `input:` | yes | `none`; a file path from the repository root, passed with `{input}`; or `N lines, each its line number`, `N lines, each the line count` or `N lines, each "TEXT"`, given on standard input. N is at least 1 and at most 10,000,000. |
| `input sha256:` | no | The SHA-256 of the input file, as 64 lowercase hexadecimal digits. A test in `crates/pappaya-cli/tests/bench.rs` checks that the checked-in file has this digest. The runner itself does not check it: it reads the file as it is on disk when it measures the row. |
| `sizes:` | in some `times` rows | Two or more sizes, whole numbers above zero, each larger than the one before, separated by spaces. The command names `{size}`, and the row is timed at each size in turn. Its value is the largest step: the median at one size over the median at the size before. With `bar: under 2.5`, a row whose sizes double misses its bar when any doubling takes more than 2.5 times as long. |
| `timing:` | no, `ms` rows only | `W warm-ups, R runs`: time the command once with exactly W warm-ups (at most 2,000) and R timed runs (2 to 1,000), with no untimed runs, in place of the usual batches. |
| `command:` | yes | The command, split on spaces. A first word `pappaya` is the `pappaya` being measured. `{program}` is the program's path, `{binary}` the program built by `pappaya build` (in a `bytes` row, the path the command must write, which the tool does not build first), `{input}` the input file and `{work}` a folder of the row's own. |
| `unit:` | yes | `ms`, `ns per operation`, `bytes` or `times`, which also says how the row is measured (below). |
| `cache:` | no | `cold` or `warm`, for a build: see below. Without it the row shares the run's one cache. |
| `operations per line:` | for `ns per operation` | How many operations the program does for each input line; at least 1. |
| `check:` | for `ns per operation` | What the program prints: `the sum of the line numbers`, `the sum of the line numbers, K times` or `fib(N) times the line count` as its last line, or `each line echoed, then the sum of the line numbers`, every input line printed back in order and then the sum. |
| `status:` | no | The exit status the command must have, from 0 to 255; 0 when not given. |
| `environment:` | no | One `NAME=value` set for the command, such as `RUSTC=/usr/bin/false`. It may not set `PAPPAYA_CACHE_DIR`, which the tool sets for every row. |
| `bar:` | no | `under N`: the value the row must stay under, N a number above zero in the row's unit, such as `under 5000` for a build that must take less than 5 s. The row's `value:` line is followed by a `bar:` line that says `met` (the value is below N), `missed` (it is N or more) or `not judged` (the row has no value). A bar is reported, not enforced: it does not change the exit status. |

The tool refuses a row with an unknown or repeated field, a missing required one, an unknown unit, cache or placeholder, a `check:` or `operations per line:` line outside a `ns per operation` row, an input file the command never names, an `input sha256:` that is not 64 lowercase hexadecimal digits or that names no input file, `sizes:` that are not two or more growing whole numbers above zero, a `{size}` placeholder without `sizes:` or `sizes:` without one, a `timing:` line that is not `W warm-ups, R runs` within its limits or that is outside an `ms` row, or a size row whose command does not write `{binary}`. It also refuses, before anything is generated or timed, a generated program shorter than 15 lines or longer than 1,000,000, a generated locals program with no locals or more than 1,000,000, nested depths that do not grow from at least 1 to at most 10,000, zero operations per line, more than 10,000,000 input lines, and a `check:` whose value for N or 2N lines does not fit in a 64-bit `Int`. Each refusal names its row and says why.

## How each number is measured

- **Commands** (`ms`): ten timed runs, taken as five runs of `hyperfine -N --warmup W --runs 2`, one after another, in the row's own folder. The results file records the median, minimum, maximum and sample standard deviation of all ten, the batches and the warm-ups before each; the value is the median (the mean of the middle two). Before it is timed, the command runs twice and must exit with the row's `status:` both times, and every timed run must exit with it too: hyperfine's `--ignore-failure` lets a nonzero status through, and the tool then reads each run's exit status from hyperfine's JSON and fails the row if any differs. A report without a wall-clock time and an exit status for every run fails the row, and so does a batch whose report does not give exactly two times, each a number of seconds above zero. The last report is removed before each batch, so a batch hyperfine wrote no report for fails the row rather than reading the last one again.
- **Batches:** the processor's clock changes from one moment to the next on a shared machine, and the 1-minute load does not show it. On the M4 Pro, 32 timings of `native/add` at 200,000 lines, each of ten runs taken in one go, took the same cycles to within 1% while their clock ran from 3.81 to 4.45 GHz; the slowest, at 3.81 GHz, had a median 15% above the median of the 32 and a spread of 3.8%, so the 10% rule passed it. Ten runs in one go measure one moment. Five batches of two, each after its own warm-ups, take the ten from five moments, so a slow moment gives two of the ten runs, not all ten: those two move the median by at most one place among the other eight, or spread the ten past 10%, which makes the row noisy and reruns it. One place can still be a large step when the other moments differ from each other, so batching narrows the drift between runs but does not rule it out.
- **Warm-ups:** before each batch, W is the number of runs that fill 1 s at the pace of the faster of those two untimed runs, at least 3 and at most 2,000: 770 for a 1.3 ms run, 29 for a 35 ms run, and 3 for anything from a third of a second up. The processor runs slowly after a pause (a build, the 60 s pause between attempts) and takes tens of milliseconds of work to reach full speed, so a millisecond command timed after 3 warm-ups is timed while it speeds up; a second of warm-ups absorbs that. The faster run sets the pace because the first run of a newly built binary also waits for macOS to check it, 35 ms or more, which would cut the warm-ups to a few dozen. A row in ns per operation and a growth row warm each size up at the pace of that size's own untimed runs, and time the two sizes in turn, a batch of the smaller (N lines, or the shallow program) and then one of the larger (2N lines, or the deep program), five times, so both sizes are timed across the same stretch of time.
- **Builds**: a `cold` row gives every run, the untimed runs (two, or two at each size for a row in nanoseconds per operation) and the warm-ups included, a fresh empty `PAPPAYA_CACHE_DIR` (hyperfine's `--prepare` runs `pappaya-bench empty-folder` on it), so each build compiles the runtime too. A `warm` row has a cache of its own, filled by the first untimed run and emptied after the second, so the first batch's warm-ups fill it again. `{binary}` is built once per run, into the run's shared cache, before the row that needs it.
- **Running code** (`ns per operation`): the script writes N lines, and 2N lines, and gives each file to the program on standard input; no program holds N, and each counts and uses its lines as it reads them, so the compiler cannot fold the loop. The value is (median t(2N) minus median t(N)) / (N times the operations per line), so start-up cancels. Two checks come first and after:
  - **Output check:** before either size is timed, the program runs twice on N lines and twice on 2N lines. The last line it prints must be the `check:` value, which the tool computes for that line count itself, and for an echoing check every line before it must be the matching input line; otherwise the row fails and nothing is timed.
  - **Work check:** median t(2N) must be at least 1.5 times median t(N). Otherwise the row is "work not observed" and has no value. This is judged before noise, since it is a property of the program rather than of the machine: a program whose time does not grow is "work not observed" even when its timings are noisy too.
- **Growth** (`times`): the command runs on the shallow and the deep `nested negatives` program, each timed as a command. The value is the deep median divided by the shallow one. Each is a whole command, start-up included.
- **Scaling** (`times` with `sizes:`): the command runs at each size, each warmed up at its own pace and timed as a command, a batch of each size in turn, five times. The results file records every size's timing, and the value is the largest median of one size over the median of the size before. Any noisy size makes the row noisy.
- **Fixed timing** (`timing:`): an `ms` row with `timing: W warm-ups, R runs` skips the untimed runs and the batches: one `hyperfine -N --warmup W --runs R` call, whose report must give exactly R times, makes its timing.
- **Size** (`bytes`): the command writes `{binary}` once, and the value is its size in bytes. `pappaya build` links with symbols stripped, so this is the stripped size. A size row is not timed, so the load and noise rules below do not apply to it, though its load is still recorded.

### Noise and reruns

- **Load:** the 1-minute load average is recorded before each attempt. Above 2.0, a timed row is "not measured: load X" and hyperfine does not start.
- **Noise:** a timing whose ten runs spread by more than 10%, (maximum minus minimum) / median, makes its row "noisy".
- **Reruns:** a row that is not measured, noisy or "work not observed" is rerun whole, after a 60 s pause, at most three more times. Every attempt stays in the results file with its reason. The first attempt that passes every check is the row's value. If none does, the row's value is `rejected, not to be cited`, and no ticket may cite it as evidence. A row whose command or output check fails is `failed`; it is not rerun, and it has no value either.

### The results file

It starts with `Pappaya speed and size baseline`, then names the commit and whether the tree was clean before the results file was made, the machine (chip, model and cores), the target (the `host:` line of `rustc -vV`, the target rustc builds for when it is given no `--target`, as `pappaya build` gives it none), the system (macOS version and build, or `uname -sr` elsewhere), `rustc --version`, `hyperfine --version`, the start time in UTC, the three load averages at the start and at the end, and the rules above. Then, for each row, `row NAME`, one `attempt N:` line for every attempt (its load, its timings rounded to one decimal from 100 up, two from 10 and three below, and its verdict), one `value:` line and, for a row with a bar, one `bar:` line. A `value:` line holds the full precision of the measured value, so a comparison reads exactly what was measured. Reading a results file refuses one that names a row twice or holds a value that is not a finite number above zero.

### Comparing

`--compare FILE` on a run, or `pappaya-bench compare OLD NEW`, reads the `value:` lines of two results files and prints one line per row. A row whose value is more than 5% above the stored one (slower, or for `bytes` larger) is flagged: exactly 5% is not, and anything above it is. A row rejected or failed in either file, missing from either, or measured in another unit is not compared. A flag does not change the exit status: on the M4 Pro it is a measurement, not a pass or a fail. `pappaya-bench compare` exits 0 whenever it can read both files, and 1 when it cannot read one or one is not a valid results file; a run with `--compare` exits 1 for the same reasons, and when it cannot measure or write its results.

## Adding a row

A ticket that measures something adds its own row file in the right folder of `rows`, with a line naming it in that folder's `README.md`, and any program it needs in `programs`, with a line in `programs/README.md`. It never edits another row's file. It runs `bench/run --only FOLDER/NAME` and attaches the results file to its pull request; a stored baseline goes in `results`, with a line in `results/README.md`.

When adding a program or changing lowering, inspect the emitted Rust and update `every_bench_program_emits_its_exact_number_of_clone_calls` in `crates/pappaya-cli/tests/bench.rs` if the expected calls change. The test counts explicit `.clone()` calls in source, even in branches that a run might skip. It does not measure allocations or assert a Rust line count or binary size.
