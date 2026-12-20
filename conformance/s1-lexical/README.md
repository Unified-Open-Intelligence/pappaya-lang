# conformance/s1-lexical

Conformance tests for spec rule S1. Lexical rules: names, keywords, numbers, strings, characters, and the refusal of comment syntax (`//`, `/*` and `*/` are P0009).

| Files | Kind | What it checks |
|---|---|---|
| `unterminated-string.papx`, `unterminated-string.expect` | `error` | A string that does not close on its line. |
| `unknown-character.papx`, `unknown-character.expect` | `error` | `@` is not a Pappaya character. |
| `unknown-escape.papx`, `unknown-escape.expect` | `error` | `\q` is not one of the four escapes. |
| `non-ascii-name.papx`, `non-ascii-name.expect` | `error` | Names are ASCII only. |
| `keyword-as-name.papx`, `keyword-as-name.expect` | `error` | A keyword cannot name a variable. |
| `int-too-big.papx`, `int-too-big.expect` | `error` | One past the largest Int. |
| `reserved-once.papx`, `reserved-once.expect` | `error` | `once` belongs to the effects chapter. |
| `reserved-cancellable.papx`, `reserved-cancellable.expect` | `error` | `cancellable` belongs to the effects chapter. |
| `int-edges.papx`, `int-edges.expect` | `value` | The largest and smallest Int literals. |
| `minus-after-value.papx`, `minus-after-value.expect` | `value` | After a value `-` subtracts; elsewhere it starts a literal. |
| `string-escapes.papx`, `string-escapes.expect` | `value` | The four escapes survive a round trip. |
| `float-literal.papx`, `float-literal.expect` | `value` | Float literals, with the `-` rule. |
| `no-break-space.papx`, `no-break-space.expect` | `error` | Only spaces, tabs and line ends separate tokens. |
| `backslash-at-line-end.papx`, `backslash-at-line-end.expect` | `error` | A `\` at the end of a line leaves the string open. |
| `carriage-return-in-string.papx`, `carriage-return-in-string.expect` | `error` | A lone carriage return ends a line, so the string it splits does not close, at line 2: the program's lines end with lone carriage returns too. The `.papx` keeps them byte for byte: the repository's `.gitattributes` turns off line-end conversion and Git's whitespace check for it, which reads a carriage return as trailing space. |
| `float-too-big.papx`, `float-too-big.expect` | `error` | A Float literal must be finite. |
| `minus-after-try.papx`, `minus-after-try.expect` | `value` | `?` is a value, so the `-` after it subtracts. |
| `comment-line.papx`, `comment-line.expect` | `error` | Pappaya has no comments: a `//` line is P0009. |
| `comment-after-code.papx`, `comment-after-code.expect` | `error` | A `//` after code on the same line is P0009 too. |
| `block-comment.papx`, `block-comment.expect` | `error` | `/*` is P0009; there are no block comments either. |
| `comment-end.papx`, `comment-end.expect` | `error` | A stray `*/` is P0009 as well: it closes a comment Pappaya does not have. |
| `slashes-in-string.papx`, `slashes-in-string.expect` | `value` | `//`, `/*` and `*/` inside a string are text. |
