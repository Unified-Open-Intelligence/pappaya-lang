# pappaya-cli/tests/guide_examples

The guide, agent kit, native, new-name and earlier-form tests share the guide reader with the English readability test.

| File | What it holds |
|---|---|
| `mod.rs` | Exposes the [shared guide harness](../../../pappaya-fixtures/src/README.md). `checkout_ignores_case` reads Git’s case policy. `all_examples` loads the guide in this checkout with that policy. |
