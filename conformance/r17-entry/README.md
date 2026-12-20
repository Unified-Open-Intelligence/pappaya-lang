# conformance/r17-entry

Conformance tests for spec rule R17. `main`, the canonical printing form and the call-depth limit.

| Files | Kind | What it checks |
|---|---|---|
| `missing-main.papx`, `missing-main.expect` | `error` | A program needs `main`. |
| `main-with-parameters.papx`, `main-with-parameters.expect` | `error` | `main` takes no parameters. |
| `call-depth.papx`, `call-depth.expect` | `abort` | Calls nested more than 10,000 deep abort. |
| `call-depth-limit-runs.papx`, `call-depth-limit-runs.expect` | `value` | Exactly 10,000 nested calls still run. |
| `print-unit.papx`, `print-unit.expect` | `value` | Unit prints as `()`. |
| `print-floats.papx`, `print-floats.expect` | `value` | Floats print in the shortest form that reads back. |
| `print-strings.papx`, `print-strings.expect` | `value` | Strings print quoted and escaped. |
| `print-records-and-choices.papx`, `print-records-and-choices.expect` | `value` | Records print with fields in declared order. |
| `print-options.papx`, `print-options.expect` | `value` | Options of a choice print with their choice. |
| `print-option-and-result.papx`, `print-option-and-result.expect` | `value` | Some, None, Ok and Err print bare. |
| `built-ins-count-as-calls.papx`, `built-ins-count-as-calls.expect` | `abort` | A built-in call at depth 10,001 is too deep. |
| `empty-record.papx`, `empty-record.expect` | `value` | A record with no fields prints with empty braces. |
| `float-forms.papx`, `float-forms.expect` | `value` | Floats print plainly at zero and from 0.0001 to below 10^16, in exponent form outside (`1e-5`, `9e-5`, `1e16`). |
