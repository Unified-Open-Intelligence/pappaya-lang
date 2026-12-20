# Closed pipe isolation

`closed_stdout.rs` and `closed_stderr.rs` each need a process in which no other test can spawn a child that inherits a pipe reader.

| File | What it holds |
|---|---|
| `mod.rs` | `require(name)` runs the current test executable with `--list --format terse` and checks that only the named test appears. Even an ignored second test fails this check. |
