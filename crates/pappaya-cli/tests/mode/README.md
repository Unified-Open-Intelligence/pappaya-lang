# pappaya-cli/tests/mode

Shared by `cli.rs`, `fmt.rs` and `rewrite.rs` through `mod mode;`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `set_mode(path, mode)`, a file's or folder's Unix permission bits, and `bypasses_permissions()`, whether this runner reads a file whose mode is 0o000 (root does), found out once per test process (a stale probe file is removed first), so a test that depends on permissions can skip itself. |
