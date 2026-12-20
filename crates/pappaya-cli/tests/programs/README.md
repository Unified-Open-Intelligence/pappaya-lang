# pappaya-cli/tests/programs

Shared by `conformance.rs`, `fmt.rs`, `fuzz.rs`, `grammar.rs`, `report_writes.rs` and `safety.rs` through `mod programs;`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `programs_under(folder, extension)` and `programs_in(root, extension)`: the program files under a folder, or under one of the repository's folders, each folder in name order. It needs `root`. |
