# conformance/r4-immutability

Conformance tests for spec rule R4. `let` never changes; `var` does.

| Files | Kind | What it checks |
|---|---|---|
| `let-cannot-change.papx`, `let-cannot-change.expect` | `fix` | Assigning a `let` local; the fix turns `let` into `var`. |
| `param-cannot-change.papx`, `param-cannot-change.expect` | `error` | A parameter without a mode word is read-only. |
| `loop-item-cannot-change.papx`, `loop-item-cannot-change.expect` | `error` | A loop item is immutable. |
| `let-field-cannot-change.papx`, `let-field-cannot-change.expect` | `error` | A field of a `let` record cannot change. |
| `var-changes.papx`, `var-changes.expect` | `value` | A `var` changes. |
