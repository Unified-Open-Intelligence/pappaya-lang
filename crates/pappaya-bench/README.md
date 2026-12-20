# pappaya-bench

The tool behind `bench/`: it reads the row files, measures each timed row with `hyperfine` and the `pappaya` binary and each size row by running its command once and reading the size of the program it writes, applies the load, noise, output and work checks and the rerun rule, and writes one results file. `bench/README.md` says what it measures and how; this crate is how.

It is a program of its own, not part of `pappaya`: no crate of `pappaya` depends on it outside its tests (`the_benchmark_tool_is_not_part_of_pappaya` in `crates/pappaya-cli/tests/repo_rules.rs`). It starts processes (hyperfine, `pappaya`, the programs it builds, `git`, `sysctl`, `sw_vers`, `uname`, `rustc`), and all of that is in `src/host.rs`.

| Entry | What it is |
| --- | --- |
| `Cargo.toml` | Crate manifest: the binary `pappaya-bench` and the library `pappaya_bench`. Depends on `clap` for the command line and `serde_json` to read hyperfine's JSON. |
| `src` | The source. |
| `tests` | The row format, the checks and the rerun rule against fixed timings, the real `Host` and the `run` command with stand-in `pappaya` and `hyperfine` scripts, the results file and comparing, the output checks, generated programs and dates, and reading hyperfine's JSON. |
