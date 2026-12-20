# bench/probes

Rows and programs that show the nanosecond checks refusing a measurement that would be wrong. A normal run does not read this folder; `bench/run --rows bench/probes --out FILE` measures them. Each row has the same check and operations per line as `native/add` (the sum of the line numbers, 1,000 times), so a program that read every line and added it would pass; the inputs differ, as each row says.

| File | What it is |
| --- | --- |
| `wrong-sum.row` | Runs `wrong-sum.papx` on 200,000 lines, each its line number. Its output check fails, so the row fails and is not timed. |
| `wrong-sum.papx` | `bench/programs/add.papx` with one bug: its loop runs 11 rounds, not 10, so the sum it prints is wrong. |
| `fixed-value.row` | Runs `fixed-value.papx` on 1,000 lines, each its line number. The value it prints is right for 1,000 lines and wrong for 2,000, so both untimed runs on 1,000 lines pass the output check, the first untimed run on 2,000 lines fails it, and neither size is timed. |
| `fixed-value.papx` | Ignores standard input and prints 500500000, the right sum for 1,000 lines. |
| `bounded-work.row` | Runs `bounded-work.papx` on 1,000 lines, each the line count. Its answers for 1,000 and 2,000 lines differ and both pass the output check, but it reads one line whatever N is, so its time does not grow with N: the row is "work not observed" and rerun until it is rejected. |
| `bounded-work.papx` | Reads only the first line, the line count N, and prints 1000 times N(N+1)/2 from the formula, doing a fixed amount of work. |

`crates/pappaya-cli/tests/bench.rs` runs the wrong sum and the fixed value through the native runner, with a stand-in for hyperfine that records each call, and checks that each fails its output check and is never timed. It checks the bounded-work probe's answers at both sizes through `pappaya run`, and that the runner, given equal timings for both sizes, rejects it as "work not observed" in every attempt. `crates/pappaya-bench/tests/judge.rs` checks that a t(2N) under 1.5 times t(N) is "work not observed".
