# pappaya-cli/tests/english_example_runs

Shared by `examples.rs` and `new_names.rs` through `mod english_example_runs;`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `english_example_runs()` combines sixteen runs of the five English-only examples with all sixteen runs from `example_runs` for the three English twins. The two usage messages name the English filename. Each row records the program, its arguments, the file in `examples/` given as standard input (none means empty input), and the status, standard output and standard error the run must give. `examples.rs` runs each with `pappaya run` and as the program `pappaya build` makes, each from a fresh copy of the program and `examples/data`, and holds both to these and to the files they leave; `new_names.rs` runs each with and without the test-only new names and requires the same result. |
