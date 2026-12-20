# bench/rows/run

`pappaya run`, which checks a program and then interprets it, in ms. A ticket adding a row adds one line here.

- `hello.row`: `bench/programs/hello.papx`.
- `hello-pap.row`: `bench/programs/hello.pap`, hello world in exact English.
- `loop.row`: `bench/programs/loop.papx`, 20 million loop steps.
- `fib32.row`: `bench/programs/fib32.papx`, `fib(32)`.
- `csv-total-sales.row`: `examples/csv-total.papx` totalling the `cents` column of `examples/data/sales.csv`.
- `csv-total.row`: `examples/csv-total.papx` totalling the `cents` column of `bench/inputs/sales-2.5mb.csv`, 2.5 MB and 130,705 rows, named with its SHA-256, with exactly 3 warm-ups and 10 timed runs; bar: under 1,000 ms.
- `index-sum.row`: `bench/programs/index-sum.papx` at 4,000, 8,000, 16,000 and 32,000 items, each a whole command, start-up included, timed in turn. The results file records the four medians together, and the value is the largest step from one size to the next; bar: under 2.5, so the row misses it when any doubling takes more than 2.5 times as long. Reading a list by index once copied the whole list, which made each doubling take about 4 times as long.
- `two-thousand-lines.row`: `bench/programs/two-thousand-lines.papx`.
