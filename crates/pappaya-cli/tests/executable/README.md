# pappaya-cli/tests/executable

Shared by `bench.rs`, `build.rs`, `ci_steps.rs`, `cli.rs`, `diagnostics_json.rs`, `english.rs`, `freshness.rs`, `native.rs` and `text_file_busy.rs` through `mod executable;`, and used by `runtime_cache/mod.rs` as `crate::executable`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `write(file, text)`, the one way a test here writes a shell script it generates and then runs directly: it makes the file's folder, has a short-lived `/bin/sh` write the text into the file with `printf '%s'`, and sets the file's mode to 0o755. The test process never opens the script for writing. A test binary starts processes from many threads, and on Linux a child started by fork holds a copy of each of its parent's descriptors until it calls exec; if one of them were a script's write descriptor, running that script in the meantime would fail with `Text file busy` (ETXTBSY). The shell that writes the script starts nothing and has ended before `write` returns, so no process holds the script open for writing when a test runs it. `text_file_busy.rs` checks it. |
