# pappaya-fixtures

The CLI and English tests use the same guide reader and the same three grammar boundary programs. The compiler and native runtime have no dependency on this crate.

| Entry | Purpose |
|---|---|
| `Cargo.toml` | Internal workspace library. The guide reader uses the existing English reader, syntax and diagnostic crates, Markdown parser and Unicode character properties. |
| `src` | Shared tests use these modules to find boundary programs, read the guide and check its examples. |
