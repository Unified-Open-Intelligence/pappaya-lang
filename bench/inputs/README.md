# bench/inputs

Input files for the rows in `bench/rows`, too large for `examples/data`. The row that reads each one names its SHA-256 on an `input sha256:` line. A test in `crates/pappaya-cli/tests/bench.rs` checks that the checked-in file still has it; the runner reads the file as it is on disk when it measures the row.

| File | What it is |
| --- | --- |
| `sales-2.5mb.csv` | 2,500,016 bytes: a `region,product,units,cents` header and 130,705 rows. Row i (from 0) is region i mod 4 of north, south, east and west, product i mod 5 of tea, coffee, cocoa, juice and water, priced 400, 450, 300, 250 and 100 cents, `units` i mod 37 + 1, and `cents` the units times the price, until the file reaches 2.5 MB. The `units` column totals 2,483,227 and `cents` 744,969,550. `run/csv-total` totals its `cents` with `examples/csv-total.papx`. |
