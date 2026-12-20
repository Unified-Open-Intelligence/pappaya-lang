# conformance/r15-numbers-and-text

Conformance tests for spec rule R15. Integer division, run-time aborts, characters not bytes, the text and number built-ins, and the Float rules: each `float-` case is a `value` case named by a row of the spec's Float table, which it pins by printed text under `pappaya run` and as a native program.

| Files | Kind | What it checks |
|---|---|---|
| `index-out-of-range.papx`, `index-out-of-range.expect` | `abort` | Reading past the end of a list. |
| `negative-index.papx`, `negative-index.expect` | `abort` | A negative index. |
| `substring-out-of-range.papx`, `substring-out-of-range.expect` | `abort` | `substring` past the end. |
| `division-by-zero.papx`, `division-by-zero.expect` | `abort` | Dividing by zero. |
| `abort-keeps-output.papx`, `abort-keeps-output.expect` | `abort` | What the program wrote before an abort stays written. |
| `remainder-by-zero.papx`, `remainder-by-zero.expect` | `abort` | A remainder by zero. |
| `rounding-toward-zero.papx`, `rounding-toward-zero.expect` | `value` | Division rounds toward zero; the remainder has the dividend's sign. |
| `characters-not-bytes.papx`, `characters-not-bytes.expect` | `value` | Lengths count characters. |
| `substring-characters.papx`, `substring-characters.expect` | `value` | Positions count characters. |
| `floats-never-abort.papx`, `floats-never-abort.expect` | `value` | Float division by zero follows IEEE 754. |
| `float-sum.papx`, `float-sum.expect` | `value` | `0.1 + 0.2` prints `0.30000000000000004`. |
| `float-ties-to-even.papx`, `float-ties-to-even.expect` | `value` | A sum halfway between two Floats, and a literal halfway between two, round to the even one: `9007199254740992.0 + 1.0` gives `9007199254740992.0`, `9007199254740994.0 + 1.0` gives `9007199254740996.0`, and the literals `9007199254740993.0` and `9007199254740995.0` read as those two. |
| `float-no-fused-multiply-add.papx`, `float-no-fused-multiply-add.expect` | `value` | `0.1 * 10.0 - 1.0` prints `0.0`, where a fused multiply-add would give `5.551115123125783e-17`. |
| `float-subnormals.papx`, `float-subnormals.expect` | `value` | Halving `1.0` 1,074 times prints `5e-324`, the smallest subnormal, and once more prints `0.0`. |
| `float-signed-zero.papx`, `float-signed-zero.expect` | `value` | `0.0 * -1.0`, the literal `-0.0` and `-` of a zero all print `-0.0`; `-0.0 + 0.0` is `0.0` and `-0.0 + -0.0` is `-0.0`; a `-0.0` stored in a List, read back with `get` and added with `push` is still `-0.0`. |
| `float-infinity-and-nan.papx`, `float-infinity-and-nan.expect` | `value` | `1.0 / 0.0` prints `inf`, `0.0 / 0.0` prints `NaN`, and so does that NaN with its sign flipped. |
| `float-nan-comparisons.papx`, `float-nan-comparisons.expect` | `value` | A NaN compared with itself, and with `1.0` on each side, by all six comparisons: `==` and every ordering are `false`, and `!=` is `true`. |
| `float-equality-at-any-depth.papx`, `float-equality-at-any-depth.expect` | `value` | `==` on Floats is IEEE equality inside a List, an Option, a record, a choice and a Result too: `[0.0] == [-0.0]` is `true`, and `[n] == [n]` with a NaN is `false`. |
| `float-ordering.papx`, `float-ordering.expect` | `value` | `-0.0 < 0.0` is `false`, `-0.0 <= 0.0` and `-0.0 >= 0.0` are `true`, `1.0` is below infinity, and `0.1 + 0.2 > 0.3`. |
| `float-printing.papx`, `float-printing.expect` | `value` | The R17 form, with the fewest significant digits that read back: written out with a `.` for zero (`0.0`, `-0.0`) and for sizes from 0.0001 up to but not including 10^16, in exponent form outside it (`1e-5`, `1e16`); the infinities print `inf` and `-inf`, and a NaN prints `NaN`. |
| `float-nearest-shortest-spelling.papx`, `float-nearest-shortest-spelling.expect` | `value` | Of the shortest spellings that read back, the nearest prints: twice the smallest subnormal prints `1e-323`, not `8e-324` or `9e-324`. Of two equally near, the one farther from zero prints: 1125899906842624.25 prints `1125899906842624.3`, and its negation `-1125899906842624.3`. |
| `float-match-pattern.papx`, `float-match-pattern.expect` | `value` | A Float literal pattern matches as `==` does: `0.0` matches `-0.0` and no NaN. |
| `text-builtins.papx`, `text-builtins.expect` | `value` | split, join, trim, to_lower and substring. |
| `split-the-empty-string.papx`, `split-the-empty-string.expect` | `value` | Splitting the empty String gives `[""]` with a separator and `[]` with an empty one; `split_words` on a String with no words gives `[]`. |
| `text-tests.papx`, `text-tests.expect` | `value` | contains, starts_with and is_digit. |
| `parse-int.papx`, `parse-int.expect` | `value` | parse_int accepts an optional `-` and decimal digits only. |
| `checked-and-get.papx`, `checked-and-get.expect` | `value` | checked arithmetic and `get`. |
| `int-builtins.papx`, `int-builtins.expect` | `value` | min, max, abs, clamp and to_string. |
