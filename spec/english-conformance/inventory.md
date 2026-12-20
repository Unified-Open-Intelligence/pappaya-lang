# The English cases, counted by class

How many cases `spec/english-conformance/` holds in each class, read from their `.expect` files. `just english-cases` writes this file; the tests of `crates/pappaya-cases` fail, naming the class, when a case is added or removed and the file is not written again.

| Class | Cases |
|---|---|
| accepted, one `.pap` file | 205 |
| accepted, a folder of `.pap` files | 1 |
| accepted, strict code first (`.papx`) | 92 |
| refused, `E0100` | 30 |
| refused, `E0105` | 2 |
| refused, `E0110` | 2 |
| refused, `E0111` | 1 |
| refused, `E0112` | 4 |
| refused, `E0113` | 4 |
| refused, `E0115` | 1 |
| refused, `E0116` | 3 |
| refused, `E0118` | 4 |
| refused, `E0119` | 1 |
| refused, `E0200` | 3 |
| refused, `E0201` | 2 |
| refused, `E0203` | 2 |
| refused, `E0204` | 4 |
| refused, `E0206` | 1 |
| refused, `G0001` | 15 |
| refused, `G0002` | 19 |
| refused, `G0003` | 89 |
| refused, `G0004` | 7 |
| refused, `G0005` | 43 |
| refused, `G0006` | 29 |
| refused, `G0007` | 53 |
| refused, `G0009` | 48 |
| refused, `G0010` | 1 |
| refused, `G0011` | 1 |
| refused, `P0008` | 9 |
| refused, every code | 378 |
| refused, with a control | 323 |
| every case | 676 |
