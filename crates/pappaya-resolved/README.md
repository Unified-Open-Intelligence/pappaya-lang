# pappaya-resolved

The resolved program: what the checker returns for a valid program and the only thing the interpreter runs. It sits between the two so that the interpreter depends on the program's form, not on the checker.

| Entry | What it is |
|---|---|
| `Cargo.toml` | Crate manifest. Depends on `pappaya-diag` (spans) and `pappaya-syntax` (the operator kinds and wrappers it shares with the syntax tree). |
| `src` | The resolved program's types. |
| `tests` | `wellformed.rs`: programs built by hand, a well-formed one accepted and each kind of broken reference and shape refused with its message. `construction.rs`: a scan of the crates' source text for where `Program::new` is written. |
