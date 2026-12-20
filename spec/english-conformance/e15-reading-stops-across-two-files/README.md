# spec/english-conformance/e15-reading-stops-across-two-files

A case with more than one file, for rule E15: reading stops at the program's 50th refusal, counted over both files, and bodies are read in reading order. Its expectation is `e15-reading-stops-across-two-files.expect`, beside this folder.

| File | What it holds |
|---|---|
| `helpers.pap` | Sixty adjectives whose conditions name nothing known. |
| `main.pap` | The main file: a procedure whose step names nothing known, and a call to it. |
