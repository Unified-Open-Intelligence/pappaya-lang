# conformance/s2-grammar

Conformance tests for spec rule S2. The grammar: one way to write each construct, precedence, trailing commas, the record-literal lookahead.

| Files | Kind | What it checks |
|---|---|---|
| `missing-semicolon.papx`, `missing-semicolon.expect` | `fix` | Insert `;` immediately after the first value at line 2, column 14. |
| `chained-comparison.papx`, `chained-comparison.expect` | `error` | Comparisons do not chain. |
| `nested-pattern.papx`, `nested-pattern.expect` | `error` | Patterns are one level deep. |
| `empty-option-parens.papx`, `empty-option-parens.expect` | `error` | An option without values takes no parentheses. |
| `lowercase-record-name.papx`, `lowercase-record-name.expect` | `error` | Record names start with an uppercase letter. |
| `trailing-comma-in-call.papx`, `trailing-comma-in-call.expect` | `error` | Arguments take no trailing comma. |
| `trailing-comma-in-parameters.papx`, `trailing-comma-in-parameters.expect` | `error` | Parameters take no trailing comma. |
| `precedence.papx`, `precedence.expect` | `value` | `*` binds tighter than `+`; `-` is left-associative. |
| `boolean-precedence.papx`, `boolean-precedence.expect` | `value` | `not` binds tighter than `and`, which binds tighter than `or`. |
| `record-literal-lookahead.papx`, `record-literal-lookahead.expect` | `value` | `LIMIT {` before a statement is a condition and a block, not a record. |
| `trailing-commas.papx`, `trailing-commas.expect` | `value` | Records, choices, record literals and lists may end with a comma. |
| `uppercase-call.papx`, `uppercase-call.expect` | `error` | Only lower names are called; records are built with braces. |
| `parenthesized-target.papx`, `parenthesized-target.expect` | `error` | A place starts with a name, so `(x) = 1;` is not an assignment. |
| `parenthesized-constant.papx`, `parenthesized-constant.expect` | `error` | A constant's value is a bare literal. |
| `header-has-no-record-literal.papx`, `header-has-no-record-literal.expect` | `value` | After `while`, `Upper {` is a condition and a block. |
| `first-error-wins.papx`, `first-error-wins.expect` | `error` | The first syntax error in reading order is reported, even before a lexical one. |
| `unit-value.papx`, `unit-value.expect` | `value` | `()` is the Unit value, with or without space inside. |
