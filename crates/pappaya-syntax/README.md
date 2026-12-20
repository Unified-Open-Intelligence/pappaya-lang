# pappaya-syntax

Turns strict Pappaya source text into a syntax tree, or into exactly one diagnostic at the first error in the file (P codes), and prints a tree back in the one canonical layout (`format`, behind `pappaya fmt`). Strict Pappaya files use the extension `.papx` (`STRICT_EXTENSION`). Also home to `deep`, the stack guard that the checker and the interpreter use too.

| Entry | What it is |
|---|---|
| `Cargo.toml` | Crate manifest. Depends on `pappaya-diag` and `stacker`. |
| `src` | Lexer, nesting limit, syntax tree, parser, printer and formatter. |
| `tests` | Parser tests against spec S1 to S3, and the formatter's layout tests. |
