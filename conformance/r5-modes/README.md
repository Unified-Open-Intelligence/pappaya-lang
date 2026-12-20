# conformance/r5-modes

Conformance tests for spec rule R5. Parameter modes: `inout` and `sink`.

| Files | Kind | What it checks |
|---|---|---|
| `missing-inout.papx`, `missing-inout.expect` | `fix` | `push` takes `inout`; the fix inserts the marker. |
| `use-after-sink.papx`, `use-after-sink.expect` | `error` | A variable given away with `sink` cannot be used. |
| `sink-in-loop.papx`, `sink-in-loop.expect` | `error` | A variable sunk in a loop must be assigned again before the body ends. |
| `inout-on-let.papx`, `inout-on-let.expect` | `error` | An `inout` argument must be a mutable place. |
| `inout-on-literal.papx`, `inout-on-literal.expect` | `error` | A literal is not a place. |
| `marker-mismatch.papx`, `marker-mismatch.expect` | `error` | `inout` on a read-only parameter. |
| `inout-writes-back.papx`, `inout-writes-back.expect` | `value` | Changes to an `inout` parameter reach the caller. |
| `inout-field-and-item.papx`, `inout-field-and-item.expect` | `value` | `inout` works on a field of a list item. |
| `sink-then-reassign.papx`, `sink-then-reassign.expect` | `value` | A sunk variable is usable again once assigned. |
| `sink-in-while-condition.papx`, `sink-in-while-condition.expect` | `error` | A `while` condition runs again each pass, so its sink repeats. |
| `sink-in-returning-branch.papx`, `sink-in-returning-branch.expect` | `value` | A branch that returns does not give its sink to the code after it. |
| `sink-in-later-else-if.papx`, `sink-in-later-else-if.expect` | `value` | An `else if` condition gives away only for its own branch and those after it. |
| `wrong-marker-does-not-sink.papx`, `wrong-marker-does-not-sink.expect` | `error` | A `sink` marker on a read-only parameter is wrong, and the variable stays usable. |
