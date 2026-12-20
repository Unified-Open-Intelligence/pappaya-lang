# pappaya-cli/tests/chapter-one

Example programs for the guide's first chapter, `docs/guide/01-a-first-program.md`, each beside the result it must give; `guide.rs` requires that page's programs to be these files byte for byte, and the output, refusal heading and statuses it shows for running, building and refusing them to be the ones these files give. It requires the same of the second chapter, `docs/guide/02-building-a-binary.md`, which builds `sum.pap` twice, once named with `-o`. The size row `bench/rows/size/chapter-one-sum.row` measures the program `pappaya build` makes of `sum.pap`. `chapter_one.rs` copies each program into a fresh scratch folder, runs the `pappaya` binary on it there, and compares what it gets with the program's expected-result file; it also builds each program and holds the build, and the program it makes, to the same file. `build.rs` builds `sum.pap` once more with no network, cold and warm, and holds the program it makes to the `output` lines of `sum.expect`. `clean_folder.rs` builds `sum.pap` with a new cache, deletes the cache, and runs the program it makes alone in a clean folder, where it must print `55` and give what `pappaya run` gives. `native.rs` puts `sum.pap` and `sum-refused.pap`, and `new_names.rs` `sum.pap`, on a probe guide page. Before changing an expected result, document the intended behaviour and why it changed.

| File | What it holds |
|---|---|
| `sum.pap` | The positive case: it starts a total at 0, adds each number from 1 to 10 to it, and says the total. |
| `sum.expect` | What `pappaya run sum.pap`, and the program `pappaya build sum.pap` makes, give: standard output `55` and a line end, and status 0. |
| `sum-refused.pap` | The negative case: `sum.pap` with `the totl` in its third sentence, a name no earlier sentence makes. |
| `sum-refused.expect` | What `pappaya check sum-refused.pap`, `pappaya run sum-refused.pap` and `pappaya build sum-refused.pap` give: status 3, and as the first line on standard error the refusal with code `G0005`, sentence 3 and the place `sum-refused.pap:3:1`. |

**The format.** An expected-result file is a chapter-specific subset of the format of `spec/english-conformance/`: lines of a key, a colon, a space and a value, with these keys and their meaning there.

| Key | Meaning |
|---|---|
| `expect` | `accept` or `refuse`, once. |
| `output` | For `accept` only: each line written to standard output, in order. At least one is listed. |
| `diagnostic` | For `refuse` only, once: the first line of the refusal, as `pappaya check` prints it: code, rule in brackets, `at` and the place in the program, `, sentence` and the sentence number, place in the file in brackets as `FILE:LINE:COLUMN`, `: ` and the sentence. |
| `status` | The exit status, once. Unlike in `spec/english-conformance/`, it is always written, 0 included. |

Two more differences from that format: only the refusal's heading is compared, so its wording on the line under the heading is not recorded; and there are no other keys.

**What comes from the files and what is asserted directly.** The `.expect` files supply three things: the exit status (for `run` on `sum.pap` and the program `build` makes of it, and for `check`, `run` and `build` on `sum-refused.pap`), standard output on success (for the same runs of `sum.pap`), and the refusal heading, read into its parts, its code, rule, place in the program, sentence number, file, line, column and sentence (for `check`, `run` and `build` on `sum-refused.pap`). Everything else is asserted directly, not read from a file: standard error is empty on success, standard output is empty on a refusal, and `check` on `sum.pap` gives status 0 with empty standard output and standard error.

**What the test refuses.** A file fails, naming the problem, if it:

- has no `expect` or `status` line, no `output` line for `accept`, or no `diagnostic` line for `refuse`;
- has a second `expect`, `status` or `diagnostic` line;
- has a line that is not a key, `: ` and a value (such as `output:55`), or a key not listed above;
- has `output` on a refusal or `diagnostic` on an accept;
- has a `diagnostic` line without its code, rule, place in the program, sentence number, file, line or column, each named as `code`, `rule`, `at`, `sentence`, `file`, `line` or `column`; a sentence number, line or column not written plainly (digits with no sign and no leading zero, so `03` and `+3` are refused) is named the same way; a sentence number with no place in brackets after it names `file`, `line` and `column` together.

A difference between what the binary gives and the file fails naming the field: `status`, `output`, `error`, and for a refusal each part of the heading, `code`, `rule`, `at`, `sentence`, `file`, `line`, `column` and `text` (the sentence), or `diagnostic` when the first line on standard error cannot be read as a heading. Each `.pap` file needs its `.expect` file and each `.expect` file its `.pap` file; a hidden fixture such as `.orphan.pap` needs its partner too. Any other entry here but this README and local clutter that `.gitignore` ignores (`.DS_Store` and `*.swp`, the shared list in `../clutter`) fails.
