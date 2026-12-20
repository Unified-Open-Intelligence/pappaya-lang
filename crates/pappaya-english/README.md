# pappaya-english

Exact English (`spec/english-v0.md`, rules E1 to E16), with no AI: reads `.pap` programs into the strict syntax tree the core checks and runs (E1 to E11, E14), refuses with the `G` codes and the core's own codes at the sentence (E15), and says strict programs back in exact English (E12). The `pappaya` command (`crates/pappaya-cli`) uses it for `check` and `run` on `.pap` files and on folders holding `main.pap`.

| Entry | What it is |
|---|---|
| `Cargo.toml` | Crate manifest. Depends on `pappaya-diag`, `pappaya-syntax` and `pappaya-check`; its tests also use `pappaya-rust`, to lower English programs and check their Rust source map, and `pulldown-cmark`, to read the chapter's rules as they render. The test dependency `pappaya-fixtures` supplies the guide harness and grammar boundary cases. Both crate features are for tests only. `test-names` compiles in the synonyms that only tests add (`src/names.rs`) and turns on `pappaya-check`'s feature of that name, and nothing turns it on but `pappaya-cli`'s dev-dependencies; `test-measures` compiles in `measures` and `Measures`, the counts the reader keeps for each sentence (`src/reader.rs`, `src/program.rs`), and nothing turns it on but this crate's own dev-dependency on itself, so its tests read the counts. A normal build has neither. |
| `src` | The reader, the mapping to the core, the source map of each sentence's place (E13.3), the tree comparison of E13.2 and the say-back. |
| `tests` | The English conformance cases in `spec/english-conformance`, run in both directions, and the round trip over every strict program in `conformance/`, `examples/` and `spec/english-conformance/` and over seeded mutants. |
