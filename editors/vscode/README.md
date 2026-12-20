# Pappaya for VS Code and Cursor

Open a `.pap` file to write exact English or a `.papx` file to write strict Pappaya. This extension adds syntax highlighting, matching pairs and snippets. It contains no executable code. Install the Pappaya CLI separately to check, explain or run a program.

## Try a program

1. In the Command Palette, choose **Extensions: Install from VSIX...** and select `pappaya-0.0.1.vsix`. Reload the window if prompted.
2. Save an empty file as `scores.pap`. The status bar should show **Pappaya English**. If another extension claimed the file, click the language name and choose **Pappaya English**.
3. Choose **Snippets: Insert Snippet** and select **Test a score boundary**. Tab through the editable values. Leave the defaults for this run.

```text
For each score from 49 to 51:
1. If the score is at least 50, say "pass".
1. Otherwise, say "fail".
```

Both branches use step 1 because the `Otherwise` belongs to that `If`. Save the file, open a terminal in its folder and try the program.

```console
$ pappaya check scores.pap
$ pappaya run scores.pap
fail
pass
pass
```

Change `at least` to `more than` and run it again. Only the middle answer changes. Highlighting helps you spot the words. The checker and the run tell you what they mean.

## Snippets

Type a prefix and invoke **Trigger Suggest**, or use **Snippets: Insert Snippet**. Each snippet works on its own in a new file.

| Language mode | Prefix | What it inserts |
|---|---|---|
| Pappaya English (`.pap`) | `say` | Print one line of text. |
| Pappaya English | `let` | Give text a name and print it. Editing the name changes both uses. |
| Pappaya English | `scores` | Try three scores around the pass mark. |
| Pappaya English | `divide` | Divide whole numbers with an explicit note about the remainder. |
| Pappaya Strict (`.papx`) | `main` | Print one line from a strict program. |

Pappaya has no comments. The editor leaves comment shortcuts unconfigured. A chapter heading in English is part of the program.

## Optional tasks

The extension never starts the compiler. To run a command from the editor, copy the example `editors/vscode/tasks.json` from the source tree into your project's `.vscode/tasks.json`. If you already have tasks, merge the four entries into your existing `tasks` array. Make sure the editor can find `pappaya` on `PATH`.

Save a `.pap` or `.papx` file, keep that tab active and choose **Tasks: Run Task**. Select **Pappaya check**, **Pappaya explain**, **Pappaya run** or **Pappaya build**. Each task passes the active file as a single argument to the CLI, with its folder as the working directory. Output appears in the terminal.

Run executes your program. Build creates an executable beside the source and refuses to replace a file of the same name. Choose these actions only for programs you trust.

## Extension files

| Entry | What it contains |
|---|---|
| `package.json` | Language IDs `pappaya-english` and `pappaya`, file associations, grammars and snippets. |
| `language-configuration-english.json` | Parentheses and double quotes for English. |
| `language-configuration.json` | Brackets, quotes, indentation and word boundaries for strict Pappaya. |
| `snippets-english.json` | The four exact English snippets. |
| `snippets.json` | The strict program template. |
| `tasks.json` | An optional workspace example. Tasks run only when you choose them. |
| `syntaxes` | The two TextMate grammars and their scope reference. |
