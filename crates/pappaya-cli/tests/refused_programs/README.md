# pappaya-cli/tests/refused_programs

Shared through `mod refused_programs;`, by `closed_stderr.rs`, `diagnostic_format.rs`, `diagnostics_json.rs` and `rule_registry.rs`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | Two programs each refused once: `STRICT_PROGRAM`, a `let` assigned again and an `if` on a number, which the checker refuses at two places, the first with a fix; and `ENGLISH_TWICE`, a procedure defined twice, which the English reader refuses at its second definition. `legacy_json` holds the deprecated `check --json` document each gives, and the examples of `spec/diagnostics-v1.md` are what each gives under `--diagnostics json`, so all four targets share the same source text. |
