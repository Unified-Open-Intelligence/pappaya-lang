# conformance/r8-statements

Conformance tests for spec rule R8. Conditions, `while` and `for`, and the order of a place's indexes: in an assignment or an `inout` argument, an index that can abort or has an effect runs only after every index before it is checked.

| Files | Kind | What it checks |
|---|---|---|
| `condition-not-bool.papx`, `condition-not-bool.expect` | `error` | A condition must be a Bool. |
| `for-needs-list.papx`, `for-needs-list.expect` | `error` | `for` runs over a List. |
| `while-loop.papx`, `while-loop.expect` | `value` | A `while` loop. |
| `for-copies-the-list.papx`, `for-copies-the-list.expect` | `value` | `for` evaluates its list once and runs over the value it had then: pushing onto `xs` in the body adds no turns, so the loop runs twice (`total` is 3) and `xs` ends with 4 items. |
| `else-if-chain.papx`, `else-if-chain.expect` | `value` | `if`, `else if` and `else`. |
| `assign-index-checked-first.papx`, `assign-index-checked-first.expect` | `abort` | With `xs = [[0]]`, `xs[1][1 / 0] = 2;` checks the first index before the second runs: `R0002`, not `R0003`. |
| `inout-index-checked-first.papx`, `inout-index-checked-first.expect` | `abort` | The same order for an `inout` argument: `bump(inout xs[1][1 / 0])` is `R0002`. |
| `assign-effect-index-checked-first.papx`, `assign-effect-index-checked-first.expect` | `abort` | An index with an effect waits for the indexes before it: with `xs = [[0]]`, `xs[1][mark(out)] = 2;` aborts with `R0002` before `mark` runs, so nothing is printed. |
| `assign-effect-index-runs.papx`, `assign-effect-index-runs.expect` | `exit` | When the prefix is in range the index runs once and the assignment lands: `xs[0][mark(out)] = 2;` prints `mark`, then `main` returns `[[2]]`. |
| `inout-effect-index-checked-first.papx`, `inout-effect-index-checked-first.expect` | `abort` | The same order for an `inout` argument: `set(inout xs[1][mark(out)], 2)` aborts with `R0002` before `mark` runs, so nothing is printed. |
| `inout-effect-index-runs.papx`, `inout-effect-index-runs.expect` | `exit` | The same for an `inout` argument whose prefix is in range: `set(inout xs[0][mark(out)], 2)` prints `mark`, then `main` returns `[[2]]`. |
| `indexes-run-once.papx`, `indexes-run-once.expect` | `value` | Each index of a place runs exactly once, in order, when every index succeeds: `grid[next(inout count) - 1][next(inout count) - 1] = 5;` and `add(inout grid[next(inout count) - 2][next(inout count) - 3], 20)` leave `count` at 4, `grid[0][1]` at 5 and `grid[1][1]` at 20, so the program returns 65; an index run twice would change the count or the cell. |
| `left-to-right.papx`, `left-to-right.expect` | `value` | Operands run left to right. |
| `short-circuit.papx`, `short-circuit.expect` | `value` | `and` and `or` skip their right side when the left decides. |
| `target-before-value.papx`, `target-before-value.expect` | `abort` | An assignment checks its target before its value runs. |
