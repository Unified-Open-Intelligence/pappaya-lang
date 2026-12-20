# editors/vscode

A VS Code extension that colours Pappaya. It is declarative only: no code, no build step and no npm. To try it, copy or link this folder into `~/.vscode/extensions/pappaya` and restart VS Code. Packaging it with `vsce` comes later.

There is deliberately no `comments` entry in either language setting: Pappaya has no comments, so "toggle comment" does nothing.

| Entry | What it is |
|---|---|
| `package.json` | The extension manifest: the language `pappaya` for `.papx` files and `pappaya-english` for `.pap` files, each with its grammar and its language settings. `private`, never published. |
| `language-configuration.json` | Strict Pappaya's editor settings: the bracket pairs `{}`, `[]` and `()`, closing quotes, indent after a line that opens `{` and outdent on `}`, and what a word is (a name, or a number with its sign). |
| `language-configuration-english.json` | Pappaya English's editor settings: brackets for kinds such as `(number)`, and closing quotes. |
| `syntaxes` | The two TextMate grammars. |

`crates/pappaya-cli/tests/grammar.rs` checks the manifest names both grammars, for both extensions, with the scope names the grammar files declare.
