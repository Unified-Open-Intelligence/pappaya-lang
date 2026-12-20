# conformance/r10-errors

Conformance tests for spec rule R10. Result values and the `?` operator.

| Files | Kind | What it checks |
|---|---|---|
| `try-outside-result.papx`, `try-outside-result.expect` | `error` | `?` in a function that does not return a Result. |
| `try-error-mismatch.papx`, `try-error-mismatch.expect` | `error` | `?` needs the same error type. |
| `try-on-option.papx`, `try-on-option.expect` | `error` | `?` works on a Result only. |
| `try-propagates.papx`, `try-propagates.expect` | `value` | `?` returns the Err at once, or unwraps the Ok. |
| `convert-the-error.papx`, `convert-the-error.expect` | `value` | Matching on a Result to convert its error. |
