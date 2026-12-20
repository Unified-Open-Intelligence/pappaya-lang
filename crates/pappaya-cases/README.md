# pappaya-cases

The tool behind `just english-cases`. It reads the exact English cases in `spec/english-conformance/` and writes two things from their `.expect` files: `inventory.md`, which counts the cases by class, and the Rule, Files and Expect cells of the case table in that folder's `README.md`. Writing is only in the command (`src/main.rs`); the library reads and compares, and the tests that check the repository's folder only read it, whatever the environment.

| Entry | What it is |
| --- | --- |
| `Cargo.toml` | Crate manifest: the binary `pappaya-cases` and the library `pappaya_cases`. Depends on `clap` for the command line. |
| `src` | The source. |
| `tests` | The inventory and the case table against cases written in the tests, the command on scratch folders, and both files of `spec/english-conformance/` against its cases. |
