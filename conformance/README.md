# conformance

The conformance suite for the Pappaya v0 core chapter. Every test is a pair: a program `NAME.papx`, and beside it `NAME.expect`, which names the one spec rule the test is about and what must happen:

```
rule: R7
expect: error E0105
```

Write expected results from the spec. Never paste `pappaya` output into an expectation. For the English suite this includes `says`, `strict`, `output` and `error` lines.
A pass for `r1-types/bad-index` shows that indexing the string in that program gives E0116.
A different kind of invalid index needs its own case.

`expect` is one of:

| Expectation | Passes when |
|---|---|
| `error CODE` | the parser or the checker reports exactly one diagnostic, and it is CODE |
| `fix CODE` | as `error`, the diagnostic carries a fix, and the program checks clean once the fix is applied |
| `abort CODE` | the program checks clean and aborts at run time with CODE; what it wrote before must equal the `stdout:` and `stderr:` lines, which are empty when left out |
| `value TEXT` | the program checks clean and `main` returns a value that prints exactly as TEXT, the rest of the line |
| `exit N` | the program checks clean, runs, and ends with status N (R19); what it wrote must equal the `stdout:` and `stderr:` lines, which are empty when left out |

An optional line `at: LINE:COLUMN` also requires the diagnostic or the abort to start there. A program runs on the same host as `pappaya run` (`SystemHost`), with its standard streams recorded in memory. A program whose `main` asks for `Fs` also gets a fresh, empty temporary folder as its working directory, made for that case alone and removed afterwards; a program without `Fs` cannot touch a file and needs no folder. A relative path is joined to that folder's absolute path, so a path near the system's length limit (about 1,000 bytes on macOS) that works under `pappaya run` from a short working directory can fail here as too long. `stdin: TEXT` gives its standard input, `args: A B C` its command-line arguments (split at spaces), `closed: stdout` or `closed: stderr` a stream that refuses every write, and `platform: unix` marks a case whose answer comes from a Unix file system (such as reading `/dev/null`); on other systems it is skipped and counted as `SKIPPED`. Setup keys go only with tests that run (`abort`, `value`, `exit`); `stdout: TEXT` and `stderr: TEXT` go only with `exit` and `abort`, and a key with nothing after the colon means empty text. TEXT is the rest of the line, with the escapes `\n`, `\r`, `\t`, `\"` and `\\`. Each key appears at most once, and the code must be in the spec's code table. `abort` and `exit` tests run the whole program, including what the host writes after `main` returns (R19); `value` tests stop at the value `main` returns.

The cited rule must be the rule the code belongs to, or a rule whose text names the code (R9 names E0100, for example). A `fix` test may instead cite R16, the rule that promises fixes.

Expectations live beside the program, not in a comment inside it: Pappaya has no comments. The only comment syntax under `conformance` is in the four `s1-lexical` cases that show it is refused with P0009 (`comment-line`, `comment-after-code`, `block-comment`, `comment-end`).

The runner reads the first Markdown table under the `Diagnostic codes` level-two heading. Its columns are Code, Rule and Meaning. Each line starts with a pipe, including the delimiter line. Each code appears once with the rule and meaning the checker gives it. A code or rule may be plain text or a single code span.

Run the suite with `pappaya conformance conformance`. It prints `PASS n`, `FAIL m` with each failure and its reason, any difference between the spec's code table and the checker's (`CODE TABLE`), the spec rules no test cites (`UNTESTED`), and the diagnostic codes no test expects (`UNTESTED CODES`). It succeeds only when nothing fails, the code tables agree, every rule in `spec/pappaya-v0.md` and every code is covered, and no test cites a rule the spec does not define. `crates/pappaya-cli/tests/conformance.rs` runs the same check under `cargo test`.

| Folder | Rule | What its tests cover |
|---|---|---|
| `s1-lexical` | S1 | Lexical rules: names, keywords, numbers, strings, characters, and the refusal of comment syntax (`//`, `/*` and `*/` are P0009). |
| `s2-grammar` | S2 | The grammar: one way to write each construct, precedence, trailing commas, the record-literal lookahead. |
| `s3-nesting` | S3 | The nesting limit: 100 open brackets and 100 levels of syntax. |
| `r1-types` | R1 | Types, operators and Int overflow. |
| `r2-values` | R2 | Values, not references: an assignment, a read, a default or `sink` argument and a return copy the value; an `inout` argument is moved into the call and written back when it returns. |
| `r3-names` | R3 | Names and inference. |
| `r4-immutability` | R4 | `let` never changes; `var` does. |
| `r5-modes` | R5 | Parameter modes: `inout` and `sink`. |
| `r6-exclusive-access` | R6 | A variable passed `inout` appears nowhere else in the call or statement. |
| `r7-match` | R7 | Match coverage, patterns and case order. |
| `r8-statements` | R8 | Conditions, `while` and `for`, and the order in which a place's indexes are checked. |
| `r9-returns` | R9 | Returning a value on every path. |
| `r10-errors` | R10 | Result values and the `?` operator. |
| `r11-top-level` | R11 | Top-level items, constants, duplicate names and scopes. |
| `r15-numbers-and-text` | R15 | Integer division, run-time aborts, characters not bytes, the text and number built-ins, and the cases each row of the Float table names. |
| `r16-diagnostics` | R16 | Diagnostics that carry a machine-applicable fix. |
| `r17-entry` | R17 | `main`, the canonical printing form and the call-depth limit. |
| `r18-handles` | R18 | Handles: standard input and output, arguments and files through handles given to `main`, `IoError`, where a handle may go, and when text written to `Stdout` is delivered around other handle operations. |
| `r19-exit` | R19 | Exit status: what the host writes and the status it exits with, from the value of `main`, and that text the program wrote comes before the value, the `error:` line or the abort report. |
