# pappaya-cli/tests/every_program

Shared by `fmt.rs` and `grammar.rs` through `mod every_program;`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `programs_ending_in(extension)`: the program files under all of the repository's program folders (`conformance`, `examples`, `spec/english-conformance`). It needs `programs` and `root`, which every test file that declares it declares too. It is apart from `programs` so a test that reads one folder carries no unused code. |
