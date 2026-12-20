# pappaya-cli/tests/refused_programs

Shared through `mod refused_programs;`, by `rule_registry.rs`, `diagnostic_format.rs` and `diagnostics_json.rs`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | Two programs each refused once: `STRICT_PROGRAM`, a `let` assigned again and an `if` on a number, which the checker refuses at two places, the first with a fix; and `ENGLISH_TWICE`, a procedure defined twice, which the English reader refuses at its second definition. `legacy_json` holds the deprecated `check --json` document each gives, and the examples of `spec/diagnostics-v1.md` are what each gives under `--diagnostics json`, so the programs are written once for all three tests. |
