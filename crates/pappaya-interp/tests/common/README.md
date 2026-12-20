# common

Helpers the interpreter's test files share. Each test file that uses them includes this folder with `mod common;`.

| File | What it is |
|---|---|
| `mod.rs` | `returned`, a `return` statement with the given value, or none, at the start of the file (`Span::file_start`), for programs built by hand in `generated.rs` and `unchecked.rs`. |
