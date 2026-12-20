# pappaya-cli/tests/bounded

Shared by `agent_kit.rs` and `agent_kit_writer.rs` (for `agent_kit_maker`), `bench.rs`, `build.rs`, `cli.rs`, `closed_stderr.rs`, `diagnostics_json.rs`, `docs.rs`, `fmt.rs`, `internal_error.rs`, `report_writes.rs` and `visibility.rs` through `mod bounded;`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `started(command)`, which starts a child in a process group of its own on Unix, and `output(child)`, which reads the child's piped standard output and standard error on threads of their own and waits for it at most `HANG_BOUND`, 60 seconds, until it has ended and both streams are closed. Past that, `stop` kills the child's whole process group on Unix (the child itself elsewhere), reaps the child, and the test fails, so a `rustc` or `sh` the child started cannot outlive it. A stream the caller did not pipe reads as empty. |
