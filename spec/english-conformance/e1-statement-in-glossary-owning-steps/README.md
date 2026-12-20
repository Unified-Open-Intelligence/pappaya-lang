# spec/english-conformance/e1-statement-in-glossary-owning-steps

A case with more than one file, for rule E1: a statement outside the main file is refused, and the steps it owns are not read. Its expectation is `e1-statement-in-glossary-owning-steps.expect`, beside this folder.

| File | What it holds |
|---|---|
| `extras.pap` | A statement that owns a step naming something that does not exist, outside the main file. |
| `main.pap` | The main file. |
