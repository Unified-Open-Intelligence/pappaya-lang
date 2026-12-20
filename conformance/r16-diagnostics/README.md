# conformance/r16-diagnostics

Conformance tests for spec rule R16. Diagnostics that carry a machine-applicable fix.

| Files | Kind | What it checks |
|---|---|---|
| `let-to-var-fix.papx`, `let-to-var-fix.expect` | `fix` | The E0200 fix replaces `let` with `var`. |
| `insert-inout-fix.papx`, `insert-inout-fix.expect` | `fix` | The E0202 fix inserts the missing `inout`. |
| `insert-sink-fix.papx`, `insert-sink-fix.expect` | `fix` | The E0202 fix inserts the missing `sink`. |
