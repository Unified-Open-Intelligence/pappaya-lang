# examples/data

Input for the programs in `examples`, used by `crates/pappaya-cli/tests/examples.rs`. The English twins `word-count.pap`, `csv-total.pap` and `validate.pap` use the same inputs as the strict versions below.

| File | What it is |
|---|---|
| `poem.txt` | Five lines, one of them empty, and 14 words, for `word-count.papx` and `reverse-words.pap`; `rename.pap` refuses to rename onto it. |
| `not-text.bin` | A line with a byte that is not UTF-8, so `word-count.papx` fails with `NotText`. |
| `sales.csv` | Four rows of sales with `units` and `cents` columns, for `csv-total.papx` (totals 42 and 17300). |
| `sales-quoted.csv` | A sales file whose row 2 has a quoted cell holding commas, which `csv-total.papx` refuses rather than add up wrongly. |
| `sales-bad.csv` | A sales file whose row 3 has `seven` where a number should be. |
| `people.csv` | Three valid people, for `validate.papx`, and the header `csv-header.pap` numbers. |
| `people-quoted.csv` | One person whose name is a quoted cell, which `validate.papx` reports as a bad row. |
| `people-no-header.csv` | One valid person and no header row, so `validate.papx` refuses it. |
| `people-bad.csv` | Five people, four of them invalid: an empty name, an email without `@`, an age that is not a number, and a row with two cells. |
| `draft.txt` | One line, the file `rename.pap` renames. |
