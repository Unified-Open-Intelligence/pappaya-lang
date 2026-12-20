# pappaya-cli/tests/legacy_json

Shared through `mod legacy_json;`, by `rule_registry.rs` and `diagnostic_format.rs`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | The deprecated `check --json` document that each program of `refused_programs` gives, byte for byte: `STRICT_JSON` for `STRICT_PROGRAM` and `ENGLISH_TWICE_JSON` for `ENGLISH_TWICE`. `rule_registry.rs` runs `check --json` on each program and compares the document; `diagnostic_format.rs` holds the two examples of `spec/diagnostics-v1.md` to the same documents; so the documents are written once. |
