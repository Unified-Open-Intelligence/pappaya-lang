# bench/results

Preliminary results, one file per stored run of `bench/run`, named `DATE-COMMIT.txt`. Each names the commit, the machine, the system, `rustc --version`, `hyperfine --version` and the load averages, then every attempt of every row and its value; `bench/README.md` describes the format. A run on another commit is compared with one of these with `bench/run --compare FILE`.

| File | What it is |
| --- | --- |
| `2026-12-14-0ebe5f8.txt` | The first baseline: all 33 rows at commit `0ebe5f8`, on an M4 Pro Mac. 28 rows have a value; `build/hello-cold` was refused for load; `native/add`, `native/fib32` and `native/hello` were noisy in all four attempts; and `native/csv-total-sales` was noisy in three, its second attempt not measured at load 2.80. |
| `2026-12-14-0ebe5f8-2.txt` | Those five rows measured again at the same commit, straight after the first run, with `--only`. `build/hello-cold` passed; the four native rows were noisy again in all four attempts, so they have no value to cite. |
| `2026-12-14-c270e07.txt` | The four native rows at commit `c270e07`, with `--only`, once each timing's warm-ups aimed to fill one second (as many as fill it at the pace of the faster untimed run, at least 3 and at most 2,000) and `native/add` added in rounds of a hundred. Each passed its first attempt. `native/add`'s 200,000-line timing ran 17% slower than in the next file, the same in all ten runs, so it passed the 10% rule, and its value, 0.218 ns, is 16% under the next file's. |
| `2026-12-14-c270e07-2.txt` | The same four rows at the same commit, in a later clean run. A run between the two was set aside, because the first file, not yet committed, made its tree read as changed. `native/fib32` was noisy in its first attempt and passed in its second; the other three passed first. |
| `2026-12-17-be4fa87.txt` | `size/chapter-one-sum` alone, with `--only`, at commit `be4fa87`, on the same M4 Pro Mac, the first file to name its target, `aarch64-apple-darwin`: the stripped size of the program `pappaya build` makes of the guide's chapter 1 sum program, which `docs/guide/02-building-a-binary.md` links. A size row is not timed, so the high load the file records does not change its value. |

The two `0ebe5f8` files were written before the tool stored values at full precision and checked every timed run's exit status and every line `native/print` echoes, so their values are rounded (one decimal from 100 up, two from 10, three below; byte counts are exact) and those two checks were weaker.
