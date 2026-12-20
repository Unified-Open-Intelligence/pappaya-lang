# pappaya-english/tests/common

The reader tests share one loader for English source files and folders.

| File | What it holds |
|---|---|
| `mod.rs` | `cases_dir`, the folder of the conformance cases, and `written_english`, a case's English as the reader gets it: its `.pap` file, or its folder's `.pap` files as the CLI picks them (`english_files_in`: `main.pap` first and the others by name, leaving out hidden entries and folders, a link to a folder included), or none for a case written in strict code. `written_english_in` applies the same lookup in a given directory. |
