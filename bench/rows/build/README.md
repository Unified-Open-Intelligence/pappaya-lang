# bench/rows/build

`pappaya build`, in ms. A cold row compiles the runtime on every build; a warm row reuses the runtime the warm-ups cached. A ticket adding a row adds one line here.

- `hello-cold.row`, `hello-warm.row`: `bench/programs/hello.papx`.
- `loop-cold.row`, `loop-warm.row`: `bench/programs/loop.papx`.
- `fib32-cold.row`, `fib32-warm.row`: `bench/programs/fib32.papx`.
- `csv-total-cold.row`, `csv-total-warm.row`: `examples/csv-total.papx`.
- `deep-list-200-warm.row`: `bench/programs/deep-list-200.papx`, warm, with the bar `under 5000`.
- `mixed-chain-1000-warm.row`: `bench/programs/mixed-chain-1000.papx`, warm, with the bar `under 25000`.
- `two-thousand-lines-warm.row`: `bench/programs/two-thousand-lines.papx`, warm.
- `hello-pap-cold.row`, `hello-pap-warm.row`: `bench/programs/hello.pap`.
- `loop-pap-cold.row`, `loop-pap-warm.row`: `bench/programs/loop.pap`.
- `fib32-pap-cold.row`, `fib32-pap-warm.row`: `bench/programs/fib32.pap`.
- `csv-total-pap-cold.row`, `csv-total-pap-warm.row`: `bench/programs/csv-total.pap`.
- `list-read-pap-cold.row`, `list-read-pap-warm.row`: `bench/programs/list-read.pap`.
- `call-pap-cold.row`, `call-pap-warm.row`: `bench/programs/call.pap`.
- `add-pap-cold.row`, `add-pap-warm.row`: `bench/programs/add.pap`.
- `print-pap-cold.row`, `print-pap-warm.row`: `bench/programs/print.pap`.
- `two-thousand-lines-emit.row`: `bench/programs/two-thousand-lines.papx` with `--emit-rust`, `--allow-other-rustc` and `RUSTC=/usr/bin/false`: the check, the lowering and the writing of the Rust, which `build` does before it looks for rustc, then status 69 with no rustc run (the flag makes `build` take `RUSTC`, which it otherwise ignores for the pinned rustc).
