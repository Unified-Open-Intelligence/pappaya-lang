# bench/rows/native

Built programs. Each is built once per run with `pappaya build`, then timed. A ticket adding a row adds one line here.

- `hello.row`: `bench/programs/hello.papx`, start to exit, in ms.
- `loop.row`: `bench/programs/loop.papx`, 20 million loop steps, in ms.
- `fib32.row`: `bench/programs/fib32.papx`, `fib(32)`, in ms.
- `csv-total-sales.row`: `examples/csv-total.papx` totalling the `cents` column of `examples/data/sales.csv`, in ms.
- `list-read.row`: `bench/programs/list-read.papx` on 100,000 and 200,000 lines, in ns per indexed read. Its hand-written Rust twin is `bench/rust-twins/list-read.rs`.
- `call.row`: `bench/programs/call.papx` on 5,000 and 10,000 lines of `20`, in ns per call.
- `add.row`: `bench/programs/add.papx` on 200,000 and 400,000 lines, in ns per checked addition.
- `print-million.row` runs `bench/programs/print-million.papx` with no input, measured in ms after three warm-ups over ten runs. Compare it to `bench/rust-twins/print-million.rs` with the same output destination.
- `print.row`: `bench/programs/print.papx` on 100,000 and 200,000 lines, in ns per print to `/dev/null`. Its output check reads every echoed line, then the sum.
- `hello-pap.row`, `loop-pap.row`, `fib32-pap.row`, `csv-total-sales-pap.row`, `list-read-pap.row`, `call-pap.row`, `add-pap.row`, `print-pap.row`: the same eight rows for the exact English twins in `bench/programs` (`hello.pap`, `loop.pap`, `fib32.pap`, `csv-total.pap`, `list-read.pap`, `call.pap`, `add.pap` and `print.pap`), built with `pappaya build`. Each is its strict row with only the program changed, which a test checks.
