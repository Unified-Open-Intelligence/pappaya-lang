# pappaya-fixtures/src/comments

The guide reader and the repository tests use one scanner for Pappaya comments.

| File | What it holds |
|---|---|
| `mod.rs` | `pappaya_markers(source)`: the line and column (`Place`) of every `//`, `/*` and `*/` outside a string, with strings read as spec S1.8 lexes them: a string ends at its closing quote or at the end of the line (`\n` or `\r\n`; a lone `\r` is text), `\"` and `\\` are escaped, and there are no raw strings or char literals. `comment_lines(source)`: the line numbers of those markers. `repo_rules.rs` reads every `.papx` file under its code roots (its `CODE_ROOTS`) with it and reads `.rs` files with `rustc_lexer` itself; `guide_examples` reads every program and draft English block in the guide with it. |
