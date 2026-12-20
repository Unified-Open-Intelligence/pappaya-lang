# pappaya-english/tests/spans

Shared by `conformance.rs` and `origins.rs` through `mod spans;`, so both read a resolved program's spans one way. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `every_span_of`, every span of a resolved program in the order `Program::respanned` visits them, read by running `respanned` itself on a copy, so the list and the walk the English mapping uses cannot differ. |
