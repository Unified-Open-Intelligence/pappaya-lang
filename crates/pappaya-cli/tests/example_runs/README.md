# pappaya-cli/tests/example_runs

Shared by `examples.rs`, `native.rs` and `new_names.rs` through `mod example_runs;`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `EXAMPLE_RUNS`, the one list of the sixteen runs of the three strict programs in `examples/`: the program, its arguments, the file in `examples/` given as standard input (none means empty input), and the status, standard output and standard error the run must give. The English twins reuse these expectations through `english_example_runs`. `examples.rs` runs each with `pappaya run`; `native.rs` builds and runs each and holds the interpreter to the same recorded result, so a run added here is checked both ways; `new_names.rs` runs each with and without the test-only new names and requires the same result. |
