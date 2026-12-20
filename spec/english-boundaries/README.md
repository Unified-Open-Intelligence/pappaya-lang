# English reader boundaries

These programs exercise long inputs accepted by the English grammar. The matching shorter examples in [English conformance](../english-conformance/README.md) demonstrate the same constructs in sentences of at most 25 words. A program can be valid even when its explanation exceeds that limit.

For each program the `.expect` file gives its independent strict mapping, English explanation and expected output. The three suites below use the same inputs from `pappaya_fixtures::boundaries::programs` on every test run.

- `crates/pappaya-english/tests/conformance.rs` checks the mapping, source locations and round trip with and without the source map.
- `crates/pappaya-cli/tests/english.rs` checks the explanation, the interpreted English and strict programs, and the native build and its output.
- `crates/pappaya-cli/tests/new_names.rs` checks that adding a built-in and a synonym preserves the readings and behavior of each English and strict program.

| Files | Behavior |
|---|---|
| `e7-long-list-holding-a-call.pap`, `e7-long-list-holding-a-call.expect` | A 22-item list contains a call. Its commas must stay inside that item. |
| `e11-call-holding-a-call-past-sixteen-commas.pap`, `e11-call-holding-a-call-past-sixteen-commas.expect` | The first argument of a call is another call with 18 arguments. The outer call still has three arguments. |
| `e15-kind-nested-to-the-limit.pap`, `e15-kind-nested-to-the-limit.expect` | A parameter at the nesting limit must read, map and run. |
