# conformance/r7-match

Conformance tests for spec rule R7. Match coverage, patterns and case order.

| Files | Kind | What it checks |
|---|---|---|
| `missing-option.papx`, `missing-option.expect` | `error` | Every option of a choice must be covered. |
| `bool-needs-both.papx`, `bool-needs-both.expect` | `error` | A Bool match needs `true` and `false`. |
| `int-needs-wildcard.papx`, `int-needs-wildcard.expect` | `error` | A match on an Int always needs `_`. |
| `unknown-option.papx`, `unknown-option.expect` | `error` | An option the choice does not have. |
| `wrong-value-count.papx`, `wrong-value-count.expect` | `error` | A pattern names one value per carried value. |
| `pattern-kind.papx`, `pattern-kind.expect` | `error` | An Option pattern against an Int, reported at `Some` (`at: 4:9`). |
| `choice-match.papx`, `choice-match.expect` | `value` | Each case binds the values its option carries. |
| `first-fitting-case.papx`, `first-fitting-case.expect` | `value` | Cases are tried in order. |
| `option-and-result.papx`, `option-and-result.expect` | `value` | Matching Some, None, Ok and Err. |
