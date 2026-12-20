# Editor support

The [VS Code and Cursor extension](vscode/README.md) recognises Pappaya English (`.pap`) and strict Pappaya (`.papx`). Both languages use TextMate grammars that other editors can reuse.

| Entry | What it contains |
|---|---|
| `vscode` | The declarative extension, installation instructions, five snippets and a manual task example. |
| `package.py` | A local package builder that checks the extension settings, verifies the task example and checks each snippet with the CLI. |

## Build a local VSIX

From the repository root, with Python 3.9 or newer and `pappaya` on `PATH`, choose an unused output path outside the source tree.

```sh
python3 editors/package.py ../pappaya-0.0.1.vsix
```

The builder uses only the Python standard library. It expands the defaults and linked fields of each snippet into a fresh program and requires `pappaya check` to succeed silently. It packages only the listed extension files, the repository licence and notice, and the VSIX metadata. It does not install or publish the result.

The Rust grammar suite checks both registrations and compares the strict grammar with the lexer. Run it from the root with `cargo test --locked -p pappaya-cli --test grammar`.
