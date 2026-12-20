# pappaya-cli/tests/english_cases

Shared by `english.rs`, `native.rs` and `new_names.rs` through `mod english_cases;`, so all three read the cases of `spec/english-conformance/` one way. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `cases()`, every case of `spec/english-conformance/` in name order, each a `Case` with its `.expect` lines, and `cases_dir()`, that folder. A `Case` gives its lines under a tag (`tagged`), whether it is accepted, where its English is (`english_source`: `File` for its `.pap` file, else `Folder` for its folder, else `Says` for its `says` lines), its strict code (`strict_program`: its `.papx` file, else its `strict` lines, else none), the files under a key, each a name and its text (`named`: `file` for the files given before the run, `written` for those the run leaves made or changed), its standard input, its status (0 when none is given), an expected stream (`stream_text`: its lines, each with a line end unless `no line end` names the stream) and what its strict code writes to standard error when run as `STRICT_FILE`, `main.papx` (`strict_error`: its `strict-error` lines, else its `error` lines). `STRICT_FILE` is the name the three tests give a case's strict code. `Case::load` also reads a single expectation from another directory, keeping that directory with the case for its source files. |
