# conformance/r11-top-level

Conformance tests for spec rule R11. Top-level items, constants, duplicate names and scopes.

| Files | Kind | What it checks |
|---|---|---|
| `duplicate-item.papx`, `duplicate-item.expect` | `error` | Two items with one name. |
| `builtin-name.papx`, `builtin-name.expect` | `error` | A function named like a built-in: `len` is reserved, so defining it is E0113. |
| `own-function-named-like-a-later-built-in.papx`, `own-function-named-like-a-later-built-in.expect` | `exit` | A program's own `twice` returns `n + 1`, so `twice(3)` prints 4; `crates/pappaya-cli/tests/new_names.rs` checks that it prints 4 with the test-only built-in `twice` too. |
| `later-built-in-used.papx`, `later-built-in-used.expect` | `error` | A program that defines no `twice` and prints `twice(3)` is E0102, since no built-in `twice` ships; `crates/pappaya-cli/tests/new_names.rs` checks that it prints 6 while a test adds the built-in. |
| `duplicate-field.papx`, `duplicate-field.expect` | `error` | Two fields with one name. |
| `local-reuses-parameter.papx`, `local-reuses-parameter.expect` | `error` | A local may not reuse a parameter's name. |
| `global-var.papx`, `global-var.expect` | `error` | No global mutable state. |
| `non-literal-constant.papx`, `non-literal-constant.expect` | `error` | A constant is a single literal. |
| `constants.papx`, `constants.expect` | `value` | Constants of each literal kind. |
| `scopes-end.papx`, `scopes-end.expect` | `value` | A name is free again once its block ends. |
