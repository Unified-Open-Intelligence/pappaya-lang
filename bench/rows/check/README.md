# bench/rows/check

`pappaya check`. A ticket adding a row adds one line here.

- `hello-pap.row`: `bench/programs/hello.pap`, in ms.
- `two-thousand-lines.row`: `bench/programs/two-thousand-lines.papx`, in ms.
- `hundred-thousand-lines.row`: the generated program of 100,000 lines, written at run time, in ms.
- `balanced-joins-800.row`: `bench/programs/balanced-joins-800.pap`, refused with `G0010` at its 257th operator (status 3), in ms, with the bar `under 10`.
- `balanced-joins-256.row`: `bench/programs/balanced-joins-256.pap`, 256 joins accepted, in ms, with the bar `under 10`.
- `english-nesting.row`: reading `Say the negative of ... 5.` with 200 and with 800 phrases, both refused with `P0008` (status 3); the value is how many times as long the deeper one takes. Four times the depth taking 16 times as long would be quadratic.
- `locals-100000.row`: `generated, 100000 locals`, written at run time: a `main` that declares 100,000 locals and then reads each once, oldest first, so a scan of the locals in scope from the newest would make 100,000 comparisons for the first read down to 1 for the last. In ms with `timing: 3 warm-ups, 10 runs`, with the bar `under 200`.
- `locals-200000.row`: `generated, 200000 locals`, the same with 200,000 locals, in ms with `timing: 3 warm-ups, 10 runs`, with the bar `under 500`.
