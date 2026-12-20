# conformance/r1-types

Conformance tests for spec rule R1. Types, operators and Int overflow.

| Files | Kind | What it checks |
|---|---|---|
| `type-mismatch.papx`, `type-mismatch.expect` | `error` | A String where an Int is declared. |
| `int-plus-string.papx`, `int-plus-string.expect` | `error` | No implicit conversion between Int and String. |
| `float-remainder.papx`, `float-remainder.expect` | `error` | `%` takes two Ints only. |
| `wrong-arg-count.papx`, `wrong-arg-count.expect` | `error` | Too many arguments. |
| `wrong-arg-count-skips-argument-types.papx`, `wrong-arg-count-skips-argument-types.expect` | `error` | With the wrong number of arguments (`f(true, 1)` for `f(n: Int)`) only `E0103` is reported, at the call: it is unknown which argument is missing or extra, so no argument is checked against a parameter type and the `Bool` given for the `Int` is not reported. |
| `unknown-field.papx`, `unknown-field.expect` | `error` | A field the record does not have. |
| `unknown-type.papx`, `unknown-type.expect` | `error` | A type that is not defined. |
| `record-literal-fields.papx`, `record-literal-fields.expect` | `error` | A record literal must give exactly the record's fields. |
| `bad-index.papx`, `bad-index.expect` | `error` | Only a List can be indexed. |
| `none-in-arithmetic.papx`, `none-in-arithmetic.expect` | `error` | `None` before an operator is still an Option, so `None - 1` is a type error. |
| `get-item-type-from-the-list.papx`, `get-item-type-from-the-list.expect` | `error` | `get` takes its item type from the list, so a `List[String]` cannot give an `Option[Int]`. |
| `known-operand-beside-unknown.papx`, `known-operand-beside-unknown.expect` | `error` | A known operand must suit the operator even when the other side's type is unknown (`Err(...)? % false`). |
| `overflow.papx`, `overflow.expect` | `abort` | Adding past the largest Int aborts. |
| `negate-smallest.papx`, `negate-smallest.expect` | `abort` | Negating the smallest Int aborts. |
| `divide-smallest-by-minus-one.papx`, `divide-smallest-by-minus-one.expect` | `abort` | Dividing the smallest Int by -1 aborts. |
| `arithmetic.papx`, `arithmetic.expect` | `value` | Int arithmetic. |
| `float-arithmetic.papx`, `float-arithmetic.expect` | `value` | Float arithmetic. |
| `string-join.papx`, `string-join.expect` | `value` | `+` joins two Strings. |
| `structural-equality.papx`, `structural-equality.expect` | `value` | `==` compares structurally; Strings compare by character. |
| `handle-wrong-stream.papx`, `handle-wrong-stream.expect` | `error` | `print` takes `Stdout` or `Stderr`, not `Stdin`. |
| `handle-for-other-stream.papx`, `handle-for-other-stream.expect` | `error` | A `Stderr` handle is not a `Stdout`. |
