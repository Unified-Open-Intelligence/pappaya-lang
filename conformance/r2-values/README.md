# conformance/r2-values

Conformance tests for spec rule R2. Values, not references: an assignment, a read, a default or `sink` argument and a return copy the value; an `inout` argument is the caller's own place, whose value is moved into the call and written back when the call returns (while the call runs, the place holds nothing any code can read).

| Files | Kind | What it checks |
|---|---|---|
| `nested-copy.papx`, `nested-copy.expect` | `value` | Changing an item two levels down in a copy (`b[0][0] = 9` after `var b = a`) leaves the original `[[1]]`. |
| `record-copy.papx`, `record-copy.expect` | `value` | Records are copied on assignment. |
| `argument-copy.papx`, `argument-copy.expect` | `value` | A function changes its own copy only. |
| `change-original-after-let.papx`, `change-original-after-let.expect` | `value` | After `let b = a`, changing an item of `a` and pushing onto it leave `b` as it was: `[[9, 2, 3, 4], [1, 2, 3]]`. |
| `nested-item-write.papx`, `nested-item-write.expect` | `value` | `xs[0][1] = 9` changes only that item of `xs`, which becomes `[1, 9]`: `row`, the list both items of `xs` were made from, stays `[1, 2]`, the other item of `xs` stays `[1, 2]`, and `before`, the copy of `xs` taken first, stays `[[1, 2], [1, 2]]`. |
| `inout-changes-only-its-place.papx`, `inout-changes-only-its-place.expect` | `value` | An `inout` argument changes only the caller's place: a copy taken with `let` before the call, and the other item of a list whose second item is passed, stay as they were. |
| `self-assignment.papx`, `self-assignment.expect` | `value` | `xs = xs;` keeps the list, and the later `return xs` still has it: `[1]`. |
| `self-assignment-every-form.papx`, `self-assignment-every-form.expect` | `value` | A value assigned to its own place, for every kind of place: a whole list, in parentheses and in a loop, a record, an enum value, a field, a list element at two depths, and an `inout` parameter and its field. Nothing changes: `4321`. |
