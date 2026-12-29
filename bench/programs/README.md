# bench/programs

The programs the rows in `bench/rows` measure. Each checks clean, but `balanced-joins-800.pap`, which `check/balanced-joins-800` expects refused (`crates/pappaya-cli/tests/bench.rs`). `examples/csv-total.papx` is measured where it lives. The programs of `check/hundred-thousand-lines`, `check/locals-100000` and `check/locals-200000` are written at run time (`generated, N lines` and `generated, N locals` in `bench/README.md`), so they are not here.

Each `.pap` program but the two balanced-joins programs is the exact English twin of the `.papx` program of the same name (for `csv-total.pap`, of `examples/csv-total.papx`): it is how Pappaya says that program back, and it maps to the same strict code, which a test checks, so the two do the same work.

| File | What it is |
| --- | --- |
| `hello.papx` | Hello world in strict Pappaya: prints `hello, world`. |
| `hello.pap` | Hello world in exact English: `Say "hello, world".` |
| `loop.papx` | 20 million loop steps of checked Int arithmetic, then prints the total. The loop count is in the program, so it is a command row, not a nanosecond row. |
| `loop.pap` | `loop.papx` in exact English. |
| `fib32.papx` | `fib(32)` by plain recursion, about 7 million calls, then prints it. |
| `fib32.pap` | `fib32.papx` in exact English. |
| `list-read.papx` | Reads one whole number per line into a list, then reads every item by index 1,000 times, adding each to a sum, and prints the sum. One operation is one indexed read added to the sum, with the loop's own counting. |
| `list-read.pap` | `list-read.papx` in exact English. Its procedure is named `'read_numbers'`, in quotes, because a procedure's name may not start with `read`, the first word of the sentence that reads a line. |
| `index-sum.papx` | Takes a count N as its one argument, pushes the numbers 1 to N onto a list, then reads every item by index, adding each to a sum, and returns the sum, N(N+1)/2. The `run/index-sum` row times it at four sizes, and the interpreter's own test runs it at the same four sizes and counts the list items copied. |
| `call.papx` | For each line, calls the recursive `fib` on the number it holds and adds the result to a sum, then prints the sum. One operation is one call; `fib(20)` makes 21,891 of them. |
| `call.pap` | `call.papx` in exact English. |
| `add.papx` | For each line, adds the number it holds to a sum 1,000 times, a hundred checked additions to a round, and prints the sum. One operation is one checked addition, with a hundredth of the loop's own counting. A round of a hundred keeps each round one chain of dependent additions, so the program runs at the speed of an addition; with ten to a round, rounds overlapped and the program ran at the processor's limit on stores and branches, which changed from one process to the next, so ten runs often spread by more than 10%. |
| `add.pap` | `add.papx` in exact English: each round is a hundred steps of `Add number to the sum.`, numbered `1.1.1.1.2.1.` to `1.1.1.1.2.100.`. |
| `print-million.papx` | Prints 1 through 1,000,000, one number per line without reading between writes. |
| `print.papx` | Prints each line it reads, adds its number to a sum, and prints the sum last. One operation is one print, with the reading and adding of its line; hyperfine sends standard output to `/dev/null`. |
| `print.pap` | `print.papx` in exact English. |
| `csv-total.pap` | `examples/csv-total.papx` in exact English, its usage message included. `'column_of'`, `'number_in'` and `'position'` are quoted because `of`, `in` and `position` are words exact English keeps for its own phrases. |
| `two-thousand-lines.papx` | The generated program of exactly 2,000 lines: 181 small functions with a loop each, and a `main` that calls them all and prints the sum. It is `pappaya-bench generate 2000` byte for byte, which a test checks. `check/hundred-thousand-lines` writes the same kind of program, 100,000 lines long, at run time. |
| `deep-list-200.papx` | 200 records, each holding a `List` of the next (`struct T0 { x: List[T1] }` to `struct T200 { n: Int }`), a function `same` that compares a `T0` with itself (`a == a`), and a `main` that sets `head` to `T0 { x: [] }`, a `T0` holding the empty list, prints `head` if `same(head)` is true, then prints `built`. It is what `deep_list` in `crates/pappaya-cli/tests/native.rs` writes, byte for byte, which a test there checks. |
| `balanced-joins-256.pap` | `Let the x be 1.` and an if whose condition joins 257 copies of `the x is 1` by 256 `and`, built balanced: each half in round brackets, at most 8 deep, so the strict code it maps to nests 13 levels. It reads in 3,862 reading steps and checks clean. It is what `balanced_joins(256)` in `crates/pappaya-english/tests/speed.rs` writes, byte for byte, which a test there checks. |
| `balanced-joins-800.pap` | The same program with 801 conditions joined by 800 `and`, at most 9 brackets deep: `check` refuses it with `G0010` at its 257th `and` (status 3). It is what `balanced_joins(800)` in `crates/pappaya-english/tests/speed.rs` writes, byte for byte, which a test there checks. |
| `mixed-chain-1000.papx` | 1,000 types, each holding the next in turn as an `Option`, a `Result`, a `List`, a choice, a record held inline and an `Option[Result[List[..], Int]]`, the same function `same`, and a `main` that sets `head` to `T0 { x: None }`, a `T0` holding no value, prints `head` if `same(head)` is true, then prints `built`. It is what `mixed_chain` in `crates/pappaya-cli/tests/native.rs` writes, byte for byte, which a test there checks. |
