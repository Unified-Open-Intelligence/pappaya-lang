# conformance/r9-returns

Conformance tests for spec rule R9. Returning a value on every path.

| Files | Kind | What it checks |
|---|---|---|
| `missing-return.papx`, `missing-return.expect` | `error` | A path that ends without a value. |
| `loop-is-not-a-return.papx`, `loop-is-not-a-return.expect` | `error` | Loops never count as returning. |
| `return-without-value.papx`, `return-without-value.expect` | `error` | `return;` in a function with a result type. |
| `value-from-unit-function.papx`, `value-from-unit-function.expect` | `error` | `return expr;` in a function without a result type. |
| `returns-on-every-path.papx`, `returns-on-every-path.expect` | `value` | An `if` with an `else` returns when every branch does. |
| `unit-function-may-end.papx`, `unit-function-may-end.expect` | `value` | A function without a result type may use `return;` or just end. |
| `explicit-unit.papx`, `explicit-unit.expect` | `value` | `-> Unit` means the same as no result type. |
