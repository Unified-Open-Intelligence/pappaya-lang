# One-word and one-bracket edits

For one source, compare the interpreter with its binary byte for byte. For two different sources that read back identically, compare what the programs do on each declared input. A diagnostic may quote `Print` where another quotes `Say` or point farther along the line after an earlier edit. The test must account for every changed byte. It never removes diagnostic-looking text from program output.

| File | Responsibility |
|---|---|
| `attribution.rs` | Matches each failing operation in a reviewed fixture to exactly one source sentence and reconstructs the expected diagnostic from the original text. The guide includes position 3 in the prices and 10 divided by zero. |
| `corpus.rs` | Builds the candidate inventory from the conformance expectations, examples and guide. Supplies the argument lists, standard input and initial files. |
| `edits.rs` | Fixes the vocabulary and generates one edit at a time. |
| `mod.rs` | Checks the canonical reading, counts the edits independently, compares each accepted edit with the original and reports coverage. |
| `observe.rs` | Records the value or structured abort, checks source attribution and compares the CLI and native runs in fresh folders. |

## Reproduce

Use a clean checkout of the candidate with the pinned toolchain. Run the focused regressions and then the full candidate test from the repository root.

```sh
git rev-parse HEAD
cargo test --locked --release -p pappaya-cli --test explanation
cargo test --locked --release -p pappaya-cli --test explanation release_candidate_explanation_sweep -- --exact --ignored --nocapture
```

Save both streams, the command status, the commit and the host target for the release review. The second command runs one test, using three workers. The default test run checks every baseline with the limited interpreter and sweeps the aborting programs and the guide’s maths examples through both engines. It skips the full sweep. Require a passing result for that named test, both cohort totals and no mismatches, panics or incomplete comparisons. A missing total, an interrupted run or zero selected tests gives no receipt.

## Inventory and inputs

The primary group includes every accepted `spec/english-conformance` case, every program in `examples`, every accepted English guide block and each named English alternative. The test uses the same readers as the other CLI tests.

- Conformance contributes 205 single files, one two-file folder and 92 strict-first cases. A strict-first case uses its checked `says` lines. Each case supplies its own `argument`, `input` and `file` entries.
- Examples use all the inputs in `example_runs` and `english_example_runs`, with the contents of `examples/data`. The times table also gets the argument `9223372036854775807`, which overflows at the second product after printing the first. A missing example or missing input list fails the test.
- The guide supplies 41 accepted English blocks and 20 named alternatives. Each uses its block’s arguments, standard input and files, with absent inputs empty. The corpus check covers 12 aborts and 14 changes to a diagnostic quotation. The two added aborts each allow both `Print` and `Show` in place of `Say`, accounting for four changes. A trace supplies its input lines in order. The guide test checks when the prompts arrive. The 78 accepted strict guide blocks run separately under `strict-guide`, including blocks with an English alternative. The twelve English and fourteen strict refusals must still be refused and supply no edits.
- For strict examples and strict guide blocks, check the strict program, generate English and check that it maps back to the same program. The edit and native replay are of the English. Keep the separate strict-guide count in the receipt.

An edit substitutes one maximal run of Unicode alphanumeric characters or underscores with another member of its case-sensitive vocabulary row, inserts one `(` or `)` at any Unicode scalar boundary including either end of a file, or removes one of those characters. The 39 rows in `edits.rs` give 104 source words and 466 directed substitutions. Overlapping rows contribute their union. Count sites even when their results are identical. Include headings, quoted text, step numbers and every file of a folder.

## Reading the report

Each `PROGRAM` row names a source, file and input counts, planned and attempted edits, edit counts by kind and vocabulary coverage. `vocabulary` counts distinct source words found and `replacements` counts directed substitutions available at those sites. Each edit must be refused by the English checker, accepted with a visibly changed canonical reading, or accepted with the same reading. Only the third group needs an execution comparison. `input_pairs` counts its completed comparisons, which can exceed its edit count.

The checker supplies each reading in its original files, including headings. For originals and equal readings the test checks E13, compares the rendered reading to actual `pappaya explain`, and requires identical lowered strict text before running an edit. A changed lowering with the same reading fails closed. The limited interpreter has 200,000 steps and a 1 MiB limit on each captured stream. Each CLI command and binary has a 60 second timeout. Use trusted repository fixtures in disposable folders. These limits do not sandbox Pappaya.

Conformance cases and example runs with declared expectations must first reproduce the expected status and streams. The test compares status, the two byte streams and final relative file names and contents for `run` and the binary. It also checks those bytes against a structured interpreter run with the program's own stderr captured separately. The two interpreter results must agree. Compare floating-point values by all 64 bits, even inside a list, record, choice, option or result. This distinguishes signed zeroes and NaN payloads while accepting two identical NaNs. An abort must match in reason and strict operation span. An abort must map to the same file, chapter and sentence. The test re-reads each source, checks the reported range and quotation against its Unicode characters and matches the failing strict expression to a reviewed English fixture. For each abort, `run --diagnostics=json` must also identify that exact range, report the same failure and return all program-written stderr as output records. Unknown operations, ambiguous owners and multi-line quotations fail until an independent check covers them.

Each `RAW` row records the file, zero-based UTF-8 byte range with the end excluded, replacement, zero-based input index and exact stderr before and after. A `MISMATCH` includes both full observations. `INCOMPLETE` names the interrupted program and site. These checks cover the declared inputs and vocabulary only. They cannot establish equivalence on every input or tell whether a person understood the reading. The stronger wording-specific checks in `old_forms.rs` still apply.
