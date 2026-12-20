# pappaya-english/tests/rewrites

The rule that a reader's message states what is wrong and proposes no fix, shared by the two test files one folder up that check it: `explain.rs` reads every text the reader's source holds, and `no_rewrites.rs` reads every refusal the conformance cases give. Each includes this folder as `mod rewrites;`.

| File | What it holds |
|---|---|
| `mod.rs` | `rewrite_words_in`, which finds in a text the words of a rewrite (`instead`, `as in`, ``write ` ``) and every clause that opens with a verb telling the writer what to do: add, begin, change, check, close, delete, drop, end, give, keep, leave, make, move, name, pass, put, remove, rename, replace, set, split, try, turn, use or write. A clause opens at the start of the text, unless the text starts with a capital (a form, such as `Give back V.`), or after a colon, a semicolon, so, or, then or and. |
