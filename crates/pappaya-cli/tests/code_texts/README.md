# Pinned help for diagnostic codes

`explain CODE` prints a heading and a help text. `explanation.rs` takes the heading from the code tables and compares the help text with `PINNED`, so a changed text needs the same change here.

| File | Responsibility |
|---|---|
| `mod.rs` | `PINNED` holds the help text of each public code, in the order of the code tables. `examples` gives pairs of programs for every code but R0005, which needs an output that refuses writes. The first program of a pair is refused or stopped with that code alone. The second follows the help text, and is accepted, or runs to its end for a run-time code. Four pairs that pass a limit of the reader are built by `past_a_limit`. |
