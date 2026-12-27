# pappaya-cli/tests/bounded

Shared by `agent_kit.rs` and `agent_kit_writer.rs` (for `agent_kit_maker`), `bench.rs`, `build.rs`, `cli.rs`, `closed_stderr.rs`, `diagnostic_format.rs`, `diagnostics_json.rs`, `docs.rs`, `explanation.rs`, `fmt.rs`, `internal_error.rs`, `report_writes.rs` and `visibility.rs` through `mod bounded;`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `try_start` gives a child its own process group on Unix and returns the launch result. `started` expects success. `output` allows 60 seconds (`HANG_BOUND`) for exit and closure of both output streams. Each pipe drains on its own thread. An unpiped stream reads as empty. A timeout kills the process group on Unix or the direct child elsewhere, reaps the child and fails the test. |

The recheck fixture in `cli.rs` runs hundreds of shell commands. Its total duration can exceed 60 seconds while work continues. It uses `output_with_progress`, whose `IdleLimit` restarts only when the fake Cargo invocation count exceeds every previous observation. The fixture caps that count at the number of calls it expects. Repeated output cannot extend the wait. A new record or a completed child observed at or after the deadline cannot reopen the wait. All other callers use a fixed deadline.
