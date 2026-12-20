# conformance/s3-nesting

Conformance tests for spec rule S3. The nesting limit: 100 open brackets and 100 levels of syntax.

| Files | Kind | What it checks |
|---|---|---|
| `too-many-brackets.papx`, `too-many-brackets.expect` | `error` | The 101st open bracket, counting the body's `{`, is too deep. |
| `brackets-within-the-limit.papx`, `brackets-within-the-limit.expect` | `value` | 90 open brackets are fine. |
| `chain-too-deep.papx`, `chain-too-deep.expect` | `error` | A chain of 98 `+` in a `return` reaches level 101. |
| `chain-within-the-limit.papx`, `chain-within-the-limit.expect` | `value` | A chain of 97 `+` in a `return` stays within level 100. |
