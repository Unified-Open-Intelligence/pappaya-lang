# docs/agents

The kit gives Claude Code, Codex and Grok a writing guide and a reference generated from this checkout. The tests run the examples with the local compiler. Loading the kit in each tool is a separate check, recorded in the table below.

| File | What it is |
|---|---|
| `skill` | `SKILL.md` describes how to write, check, run and build a `.pap` program. It covers common mistakes and points to `llms.txt` for every form. |
| `llms.txt` | Everything an agent looks a form up in, made by `just agent-kit` and never edited by hand: the files `sources.txt` names, in its order, then the help of `pappaya` and of each command its help lists (`pappaya help help` for `help`, which takes no `--help`), then one refused program for each refusal code with exactly what `pappaya check` prints on it, its hint line included where it prints one. The help and the refusals are captured from the `pappaya` built from the checkout, the help in an empty folder with `NO_COLOR=1` and `COLUMNS=80`, each refusal in a new folder; the trailing spaces the help prints are kept, and `.gitattributes` and `.editorconfig` leave them alone in this file. Each code block is labelled `pap run`, `pap refused` or `pap fragment`, as the file's first lines explain. A block of the specification becomes a `pap run` block with the case's files and results when its text is an accepted case of `spec/english-conformance/` (the worked program of E16), and a `pap fragment` otherwise. Each guide program, read by the guide test's own reader, becomes one `pap run` block, or a `pap refused` block when its status is 3, holding the page's command, files and results; the page's other blocks for it become a code span or a pointer to the part that holds them. |
| `sources.txt` | The files `llms.txt` is made from, one path on each line: the exact English chapter `spec/english-v0.md` first; then the pages of the English chapter list in `docs/guide/README.md` (the first numbered list under its Chapters heading) that it numbers 1 to 5, in the list's order; then, for each refusal code in the specification's table, in its order, one refused case of `spec/english-conformance/`. Nothing in `examples/` is a source. |

The skill file `skill/SKILL.md` is under [MIT-0](../../LICENSE-MIT-0). The reference `llms.txt` follows the specification under [Apache-2.0](../../LICENSE). The skill lists the reference size and chapter headings, links each first-draft reminder to a working repair and shows how to keep a step number when applying a fix. Where only checks are available, the writer stops after the first successful check and keeps the requested file. With the full tool, the writer reads the explanation before running the program, builds to a new name in a separate folder and compares both runs with the request.

## Installing the kit

Copy `SKILL.md` and `llms.txt` into one folder named `pappaya`, where the CLI looks for a project's skills. In a project folder, with `PAPPAYA` the path to this checkout:

| CLI | Command | Loading checked |
|---|---|---|
| Claude Code | `mkdir -p .claude/skills/pappaya && cp "$PAPPAYA"/docs/agents/skill/SKILL.md "$PAPPAYA"/docs/agents/llms.txt .claude/skills/pappaya/` | Not yet verified |
| Codex | `mkdir -p .agents/skills/pappaya && cp "$PAPPAYA"/docs/agents/skill/SKILL.md "$PAPPAYA"/docs/agents/llms.txt .agents/skills/pappaya/` | Reported by the kit's builder: Codex 0.178.0 lists the skill from the folder's `.agents/skills` in `codex debug prompt-input` |
| Grok | `mkdir -p .grok/skills/pappaya && cp "$PAPPAYA"/docs/agents/skill/SKILL.md "$PAPPAYA"/docs/agents/llms.txt .grok/skills/pappaya/` | Not yet verified |

Grok skips a project's skills in a folder it does not trust: start `grok` in the folder once and trust it.

## How it is checked

`just agent-kit` runs `crates/pappaya-cli/tests/agent_kit_writer.rs`, the one command that writes `llms.txt`. `crates/pappaya-cli/tests/agent_kit.rs`, run with `cargo test --locked -p pappaya-cli --test agent_kit`, only reads: it makes `llms.txt` again with the same code and fails on any byte of difference. It fails when `sources.txt` names a file that is missing, leaves out an English chapter 1 to 5 of the guide's list, names a guide page that is not one, names anything in `examples/`, or does not give exactly one refused case for each refusal code in the table's order. It runs every `pap run` block of `llms.txt` and `SKILL.md` with `pappaya run` and as a built program, and every `pap refused` block with `pappaya check` or the command it names, each in a new folder inside another that holds one file beside it, after the guide test's screening for paths that could leave the folder; each must give exactly what the block shows, byte for byte, and touch nothing outside its folder. A `pap run` block that names `check` or `explain` shows what that command prints, such as the say-back of `pappaya explain`. The test compares the command with the block. It also compares `pappaya run` and the built program separately with the expected result for that program and its inputs in `agent_kit.rs`. A missing result fails the test. Blocks with the same program, command and files share one run. It fails on a code block with any other label or none, and on one opened with `~~~` or by indenting. Every command `SKILL.md` names must have help, and no program of the kit may be a program of `examples/`.
