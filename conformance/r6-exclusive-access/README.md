# conformance/r6-exclusive-access

Conformance tests for spec rule R6. A variable passed `inout` appears nowhere else in the call or statement.

| Files | Kind | What it checks |
|---|---|---|
| `same-variable-twice.papx`, `same-variable-twice.expect` | `error` | One variable passed `inout` twice. |
| `inout-and-read.papx`, `inout-and-read.expect` | `error` | A variable passed `inout` and read in the same call. |
| `assign-and-inout.papx`, `assign-and-inout.expect` | `error` | A variable passed `inout` and assigned in one statement. |
| `different-variables.papx`, `different-variables.expect` | `value` | Two different variables may both be passed `inout`. |
| `inout-in-its-own-index.papx`, `inout-in-its-own-index.expect` | `error` | A variable passed `inout` cannot appear in its own place's index. |
| `inout-in-target-index.papx`, `inout-in-target-index.expect` | `error` | A variable passed `inout` in the target's index cannot be assigned. |
