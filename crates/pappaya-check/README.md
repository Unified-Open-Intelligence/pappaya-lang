# pappaya-check

The checker: takes a parsed `Program` and returns either every `E` diagnostic, sorted by source position, or, when there is none, the program in resolved form (`resolved::Program`): every name already looked up, every type already decided. The interpreter takes only that form. Rust cannot keep another crate from calling `resolved::Program::new`. `pappaya-resolved`'s `program_new_is_written_outside_tests_only_in_the_checker_source` scans the crates' source text: outside `tests` folders, `src/lib.rs` here is the one place `Program::new` is written (a renamed import or `<Program>::new` is outside what the scan sees). `Program::new` checks a program's structure and slots, not its types; for a program built by hand, `pappaya-interp` keeps this contract: The interpreter's own handling of any IR that `Program::new` accepts never panics. A run can continue indefinitely (`while true {}`), and a panic inside a host callback propagates. When a run ends, `run_main` returns a `Value` or a `Halt` and `run_program` returns a status (`u8`) or a `Halt`. They never let a handle of the wrong kind reach a host call. They do not re-check types, so a program built by hand that the checker would refuse may give any value: `7 == true` gives `false`.

| Entry | What it is |
|---|---|
| `Cargo.toml` | Crate manifest. Depends on `pappaya-diag`, `pappaya-syntax` and `pappaya-resolved`, the resolved program it builds. Its one feature, `test-names`, compiles in the built-ins that only tests add (`src/later.rs`); nothing turns it on but `pappaya-cli`'s dev-dependencies, so a normal build has none. |
| `src` | The checker. |
| `tests` | Checker tests, one file per part of the spec. |
