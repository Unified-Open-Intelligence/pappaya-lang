# pappaya-diag

Everything the tools say about a program goes through this crate, so every message carries a stable code, the spec rule it enforces, an exact source span and, where one exists, a machine-applicable fix.

| Entry | What it is |
|---|---|
| `Cargo.toml` | Crate manifest. Depends on `serde` and `serde_json` for the JSON output. |
| `src` | The source, including the rule registry (`rules.rs`), which names every spec rule as `chapter:id` and resolves the ids that diagnostics, code tables and tests cite. |
