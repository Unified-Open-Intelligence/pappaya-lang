# conformance/r3-names

Conformance tests for spec rule R3. Names and inference.

| Files | Kind | What it checks |
|---|---|---|
| `unknown-name.papx`, `unknown-name.expect` | `error` | A variable that was never declared. |
| `unknown-constant.papx`, `unknown-constant.expect` | `error` | A constant that was never defined. |
| `unknown-function.papx`, `unknown-function.expect` | `error` | A function that was never defined. |
| `cannot-infer-empty-list.papx`, `cannot-infer-empty-list.expect` | `error` | `[]` needs a written type. |
| `cannot-infer-none.papx`, `cannot-infer-none.expect` | `error` | `None` needs a written type. |
| `inference.papx`, `inference.expect` | `value` | Local types come from their initial values. |
| `locals-side-by-side.papx`, `locals-side-by-side.expect` | `value` | Locals in blocks side by side, a `for` item and a match binding each keep their own type, and their own `mut` and moves: an `Int` that changes beside a `String`, a list given away with `sink` beside an `Int` that changes, all in blocks whose locals share frame slots: `16`. |
| `expected-type-guides.papx`, `expected-type-guides.expect` | `value` | A written type lets `None` start an Option. |
| `list-items-complete-each-other.papx`, `list-items-complete-each-other.expect` | `value` | List items supply each other's types in any order. |
| `expected-type-reaches-calls.papx`, `expected-type-reaches-calls.expect` | `value` | A built-in call takes its type from where its result goes. |
| `expected-type-reaches-try.papx`, `expected-type-reaches-try.expect` | `value` | `?` takes its type from where its result goes. |
| `equality-takes-either-side.papx`, `equality-takes-either-side.expect` | `value` | `==` and `!=` take their type from either operand, in either order (`[None] == [Some(1)]`, `[Some(1)] != [None]`). |
| `index-takes-the-other-side.papx`, `index-takes-the-other-side.expect` | `value` | An indexed or `get` operand of `==` or `!=` takes its type from the other operand, in either order: `[None][0] == Some(1)` is `false`, and `Some(Ok(1)) == get([Err("e")], 0)` checks although each side alone leaves part of the type open. |
| `equality-needs-one-known-side.papx`, `equality-needs-one-known-side.expect` | `error` | `None == None` gives neither operand a type: `E0112` at the left operand. |
| `one-open-list-on-both-sides-of-equality.papx`, `one-open-list-on-both-sides-of-equality.expect` | `error` | One missing type gives one report, at the value that needs it: `let p = [];` beside `let q = [1];`, then `[p, q] == [q, p]`, is one `E0112`, at `p`'s `[]`, although `p` appears on both sides. |
| `hole-waits-for-a-later-item.papx`, `hole-waits-for-a-later-item.expect` | `value` | A hole inside `Some` in a list item waits for a later item: `[Some(None), Some(Some(1))]` is a `List[Option[Option[Int]]]`, and the `Int` taken out of its second item by two matches adds to 42. |
| `equality-pairs-run.papx`, `equality-pairs-run.expect` | `value` | Seventeen comparisons whose type comes from the other operand, run: `Some(None)` against `Some(Some(1))`, `[[]]` against `[[1]]`, `[Ok(1)]` against `[Err("no")]`, `Ok(1)` against `Err("no")`, `get([], 0)` and `[get([], 0)]` against `Some(1)` and `[Some(1)]`, and `[[None]][0]` against `[Some(1)]`, each in both orders with `==` or `!=`, then three pairs that are equal (`Some(None) == Some(get([1], 9))`, `get([1], 9) == [None][0]`, `[Some(1)] == [get([1], 0)]`). |
| `local-type-with-a-hole.papx`, `local-type-with-a-hole.expect` | `error` | A local whose value leaves part of its type unknown (`Ok([])?`) needs a written type, so a later `push` cannot change what its items are. |
| `for-needs-a-known-list.papx`, `for-needs-a-known-list.expect` | `error` | The value a `for` walks needs its whole type: `for x in Ok([])? {}` leaves the item type unknown, so `E0112` is at the walked value. |
| `match-needs-a-known-value.papx`, `match-needs-a-known-value.expect` | `error` | The value a `match` matches needs its whole type: `Err("stop")?` gives no type to what it would return, so `E0112` is at the matched value. |
| `len-needs-a-known-argument.papx`, `len-needs-a-known-argument.expect` | `error` | The argument of `len` needs its whole type: in `len(Ok([])?)` the list's item type is unknown, so `E0112` is at the argument. |
| `get-needs-a-known-list.papx`, `get-needs-a-known-list.expect` | `error` | The list given to `get` needs its whole type when nothing is expected of the result: in `match get(Ok([])?, 0) { ... }` the item type is unknown, even though the `Some` arm adds 1 to it, so `E0112` is at the list. |
