# pappaya-cli/tests/fuzzing

Shared by `docs.rs` and `fuzz.rs` through `mod fuzzing;`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `DEFAULT_CASES`, the number of mutated programs the fuzz test runs when `PAPPAYA_FUZZ_CASES` is not set, `FORMATTED_AT_DEFAULT`, how many of them parse and are formatted under the default seed, and `FORMATTED_UNLIKE_ANY_SEED`, how many of those differ from every seed program. |
