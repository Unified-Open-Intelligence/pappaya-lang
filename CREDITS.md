# Credits

Pappaya is a project of [Unified Open Intelligence](https://uoi.ai). Its source is distributed under the terms in [LICENSE](LICENSE), [LICENSE-MIT-0](LICENSE-MIT-0) and [NOTICE](NOTICE).

## Test tooling

Pappaya adapts a testing pattern from [Anthropic Rattle](https://github.com/anthropics/rattle). A refusal test can look convincing even if the checker refuses every program. A neighboring program that passes helps catch that mistake.

[The refusal test script](ci/refusal-variants.sh) adapts [Rattle’s variant script](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/tests/programs/variants.sh) for Pappaya programs, diagnostics and exit codes. The file retains its modification and copyright notices. The adaptation is confined to development tests. It gives Pappaya no formal verification guarantee.

Rattle copyright 2026 Anthropic PBC. Licensed under Apache-2.0. See [NOTICE](NOTICE).
