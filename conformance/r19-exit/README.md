# conformance/r19-exit

Conformance tests for spec rule R19. When `main` returns, the host writes its value or its error and exits with status 0 or 1, after the text the program wrote; an abort exits with status 2, even when its report cannot be written. `crates/pappaya-cli/tests/visibility.rs` also runs the cases of R19's visibility table here in both engines with standard output and standard error on one pipe, except that a `closed:` stream (standard error in `abort-report-cannot-be-written`) is an empty file open only for reading and only standard output is on the pipe.

| Files | Kind | What it checks |
|---|---|---|
| `err-string-exits-1.papx`, `err-string-exits-1.expect` | `exit` | `Err` of a String writes `error: ` and the text as it is to standard error, after the program's own output, and exits 1. |
| `err-value-exits-1.papx`, `err-value-exits-1.expect` | `exit` | `Err` of any other value writes it in canonical form; an `IoError` passed up with `?` ends the program this way. |
| `ok-unit-writes-nothing.papx`, `ok-unit-writes-nothing.expect` | `exit` | `Ok(())` writes nothing and exits 0. |
| `ok-value-is-written.papx`, `ok-value-is-written.expect` | `exit` | `Ok(v)` writes `v` in canonical form. |
| `ok-of-err.papx`, `ok-of-err.expect` | `exit` | Only the outer `Ok` is taken off: `Ok(Err(...))` is written and exits 0. |
| `err-of-ok.papx`, `err-of-ok.expect` | `exit` | Only the outer `Err` is taken off: `Err(Ok(1))` writes `error: Ok(1)` and exits 1. |
| `unit-writes-nothing.papx`, `unit-writes-nothing.expect` | `exit` | A `main` without a result writes nothing and exits 0. |
| `value-is-written.papx`, `value-is-written.expect` | `exit` | Any other value is written in canonical form and a newline. |
| `result-cannot-be-written.papx`, `result-cannot-be-written.expect` | `abort` | A value the host cannot write aborts with R0005 at `main`. |
| `output-before-abort.papx`, `output-before-abort.expect` | `abort` | Text written before an abort is delivered before the abort report. |
| `output-before-value.papx`, `output-before-value.expect` | `exit` | Text written before `main` returns comes before the value the host writes. |
| `output-before-error-line.papx`, `output-before-error-line.expect` | `exit` | Text written to `Stdout` before `main` returns `Err` comes before the `error:` line. |
| `abort-report-cannot-be-written.papx`, `abort-report-cannot-be-written.expect` | `abort` | With `Stderr` refusing writes, a program that aborts still exits with status 2. |
