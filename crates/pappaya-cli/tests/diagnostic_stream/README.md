# Diagnostic streams

`diagnostics_json.rs` supplies a read-only file. On Unix, `closed_stderr.rs` supplies a pipe whose reader has already closed. Both exercise the same CLI.

| File | What it holds |
|---|---|
| `mod.rs` | `pappaya_in` creates the command and `with_flag` adds JSON diagnostics. `with_stderr` sends standard error to the chosen destination, waits up to 60 seconds through `bounded` and returns the exit status and standard output read from a file. `status` checks that the exit code fits in one byte. `PRINTS_THEN_ABORTS` prints to both streams before dividing by zero. |
