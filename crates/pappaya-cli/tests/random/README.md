# pappaya-cli/tests/random

Shared by `diff.rs` and `fuzz.rs` through `mod random;`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `Random`, a xorshift generator: `new(seed)`, `next()` and `below(bound)` (a bound of zero panics by name), so a seeded run repeats exactly. |
