# Pappaya diagnostics: the versioned format, version 1

## What this is

For new tools, use `pappaya check --diagnostics json program.pap`. Read one record per line from standard error. The older `check --json` writes one document to standard output and reports only the first English refusal. Neither format lists alternative readings for `G0002`. Run `pappaya check program.pap` for the text report.

This document says how Pappaya writes diagnostics for tools: the versioned format, version 1, and the older `check --json` document. What a diagnostic says, and which codes and rules exist, belong to the chapters: R16 in `pappaya-v0.md` for strict programs and runs, E15 in `english-v0.md` for English programs, and the code table of each. The format is a contract for tools, not language a program is written in, so it lives beside the chapters. `diagnostics-v1.schema.json` (JSON Schema, draft 2020-12) checks each line of the format, and `diagnostics-v1.examples.jsonl` holds one line for each case the Examples part lists.

**Today.** `check`, `run` and `build` take `--diagnostics json`. A failed toolchain probe reports stage `toolchain`. A file error during a build reports stage `build`. Both exit with status 74. Set `PAPPAYA_DIAGNOSTICS=json` when running a newly built native executable to request the same record format. Other values keep the text format.

## Asking for it

- `check`, `run` and `build` take `--diagnostics json`. On `run` it goes before the file, since every argument after the file belongs to the program (R18): `pappaya run FILE --diagnostics json` hands both words to the program.
- A native binary that `build` made writes this format when its environment holds `PAPPAYA_DIAGNOSTICS=json`.
- `--json` together with `--diagnostics json` is a usage error. Once a command line holds `--diagnostics json` where its command takes it, every usage error of that command is written in this format, that one included.

## Framing

- Under this format standard error holds only lines Pappaya writes, as JSON Lines: UTF-8, one JSON object per line, each line ending in `\n`. No object holds a raw line end: a line end inside a string is the escape `\n`.
- A line is one of three records: a diagnostic object, an output record carrying the program's own standard error, or the end line.
- Standard output carries only the program's own output, as it does without the format.
- Text fields keep their characters as they are, with none of the control pictures the text form shows (E15.1). A character that JSON must escape, or that `check --json` escapes, is written as an escape, which decodes to that same character.

Keep standard output and standard error separate. If the process dies from a signal, the host may write plain text and the stream can end without a valid end record. Treat that stream as incomplete.

## Objects

Every diagnostic object holds exactly the fields below, each `null` where it does not apply. A new field needs a new version.

| Field | Value | `null` when |
|---|---|---|
| `version` | `1` | never |
| `stage` | one of the stages below | never |
| `severity` | `error`, the only severity in version 1 | never |
| `message` | what is wrong, in plain English | never |
| `code` | the diagnostic's code from a code table: `P`, `E`, `G` or `R` and four digits | the stage has no code |
| `rule` | the registry id of the code's rule, such as `core:R4` or `english:E4` (R16) | `code` is `null` |
| `file` | the file at fault, named as the text form names it: as supplied for a refusal, by its own name for a run-time abort (R19, E15.5) | no file is at fault |
| `range` | `{"start":{"line":L,"column":C},"end":{"line":L,"column":C}}`: lines and columns from 1, columns counting characters as R16 says, the end exclusive | the problem has no place in a file |
| `chapter` | the title of the chapter, as E15.1 names a refusal's place | not an English program, an opening chapter with no title, a diagnostic at the start of a file, or a failure with no source sentence |
| `sentence` | the sentence's number in its chapter, as E15.1 names it | not an English program, a heading, a diagnostic at the start of a file, or a failure with no source sentence |
| `fix` | `{"message":M,"edits":[{"range":R,"replacement":T}]}`, each `R` a range as above | no fix, or one whose edits cannot be applied mechanically (R16) |

When the host cannot write the final outcome of an English program (R19), the `R0005` record names the main file. No sentence performed that write. The `chapter`, `sentence` and `range` fields are `null`. An explicit `Say` that fails instead points at the sentence that wrote it.

A core diagnostic of an English program during checking is placed at the sentence that made the construct (E15.2); else, when no sentence made it, at the program's last sentence; else, when the program has no sentence at all, at the start of its first file: `file` is that file, `range` runs from line 1, column 1 to line 1, column 1, and `chapter` and `sentence` are `null`.

## Stages

| Stage | What it reports | `code` |
|---|---|---|
| `parse` | a strict file that does not parse (S1 to S3) | a `P` code |
| `check` | a strict program the checker refuses | an `E` code |
| `english` | a refusal of an English program, at its sentence, its heading or the start of its first file | a `G` code, or the core `P` or `E` code E15.2 reports |
| `run` | a run-time abort, under `run` or in a native binary | an `R` code |
| `build` | a file of the build that cannot be read, written, walked or made | `null` |
| `toolchain` | no rustc to run, a rustc that is not the pinned one (a rustup root inside the program's tree included), rustc refusing the code Pappaya made, or a probe of the toolchain failing, such as finding the linker on `PATH` or reading its version | `null` |
| `usage` | a command line Pappaya refuses, a destination of `build` that clashes with the program's files included, or an input file it cannot read | `null` |
| `host` | a host failure, as the Limits table of `pappaya-v0.md` gives it, and a native binary's program thread refused at start | `null` |
| `internal` | a fault in Pappaya itself that its own code catches, a malformed halt under `run` included | `null` |

Codes come from the chapters' code tables, and rule ids from the rule registry, which reads the chapters' rule headings. A code or rule id added later joins through them under version 1, with no new version. A new stage or severity, like a new field, needs a new version.

## Order

- A strict program: every error the checker finds, in source order (R16). A parse stops at its first error, so a `parse` object comes alone.
- An English program: one object for each refusal of the list E15.3 gives, in its order.
- A run, under `run` or natively: one object for its stop, when it stops.

## English refusals

An English refusal's `range` is the span the refusal blames. A core diagnostic of an English program keeps its core `code` and `rule`, such as `E0105` and `core:R7`. Its `fix` is `null` when the text form shows no `= fix:` line (E15.4), and otherwise `{"message":S,"edits":[{"range":R,"replacement":S}]}` with exactly one edit, where S is that line's sentence and R runs from the refused sentence's first word, after any step number, to its end. R is not `range`: the example of an English program refused with a fix blames a name and replaces its whole step, keeping the step's number.

What each form carries for an English program:

| Form | What it carries |
|---|---|
| Text on standard error | every refusal in E15.3's order, each with its heading, its code and rule, a core diagnostic's showing `E15` in their place, and a `= fix:` line when a sentence works, then the line saying reading stopped when the cap stopped it |
| This format | one object for each refusal of that list, its `fix` as above, and `stopped` `true` exactly when the cap stopped the reading |
| `check --json` | the first refusal alone, with no `fix` |

## The program's standard error

Under `run` and natively, what the run writes to standard error without the format, the program's writes to `Stderr` and its `error:` line (R19), is carried in output records, `{"version":1,"output":T}`: one for each `Stderr` write and one for the `error:` line, each written as that write happens, in the order written, T the text of that write. Joined in order, the texts of the output records are exactly what the run writes to standard error without the format, a last write with no line end included: nothing is added, dropped or moved. So no text of the program's is ever a line of the stream: a line it writes that reads like an end line, or like a diagnostic object, is inside T, and a write with no line end still ends its record. An output record is the program's own write: one that cannot be written, the `error:` line's included, aborts the run with `R0005`, status 2 (R18, R19), under `run` and natively, and Pappaya then writes that abort's `run` object and the end line, as Writing says. Under this format Pappaya writes nothing else to standard error: no diagnostic in the text form, and no note, such as `build`'s line naming another rustc.

## The end line

The last line is the end line, `{"version":1,"end":true,"count":N,"stopped":S}`, holding these four fields and no other. N is the number of diagnostic objects before it; output records are not counted. S is `true` when E15.3's cap stopped the reading at the 50th refusal, and `false` otherwise. The text form's line saying that reading stopped is not an object: S carries it.

Every exit Pappaya controls writes the end line, a command's and a native binary's alike, one case at a time:

| Exit | Status | What Pappaya writes |
|---|---|---|
| nothing to report: a program `check` accepts or `build` builds | 0 | the end line alone, N 0 |
| a program that runs to its end under `run` or natively (R19) | the status R19 gives | its output records in write order, then the end line, N 0 |
| a program refused at `parse`, `check` or `english`, by any of the three commands | 3 | each of its diagnostics, in the order above, then the end line |
| a run-time abort, under `run` or natively | 2 | its output records in write order; then, after the held output R19's table delivers, one `run` object, then the end line |
| a host failure the host catches, under `run` or natively, once a mode gives it (Limits) | 71 | its output records in write order; then, after the held output R19's table delivers, one `host` object, then the end line |
| a native binary whose program thread the system refuses at start (Limits) | 2, and 71 once native resource checks are implemented | one `host` object, then the end line |
| a command line Pappaya refuses, a destination of `build` that clashes with the program's files included | 64 | one `usage` object, then the end line |
| an input file Pappaya cannot read | 66 | one `usage` object, then the end line |
| a file of the build that cannot be read, written, walked or made | 74 | one `build` object, then the end line |
| no rustc to run, or a rustc that is not the pinned one, a rustup root inside the program's tree included | 69 | one `toolchain` object, then the end line |
| rustc refusing the code Pappaya made | 70 | one `toolchain` object, then the end line |
| a probe of the toolchain failing | 74 | one `toolchain` object, then the end line |
| `pappaya` panicking, which its panic hook catches | 70 | any output records written before it, then one `internal` object, then the end line |
| `run` stopping on a malformed halt: a program its checker did not accept, a length that does not fit in an `Int`, or a value that does not fit in one allocation (a list or a text) | 2 | its output records in write order, then one `internal` object, then the end line |
| a native binary's program thread ending in a panic | 1 | its output records in write order, then one `internal` object, then the end line |
| a process ended by a signal | none from Pappaya: the signal ends it | no end line |
| an allocation a native binary is refused, which Rust's allocator ends with its abort signal (Limits) | none from Pappaya: the signal ends it | no end line |

Under `run`, a list or a text that does not fit in one allocation is the Limits table's row "Allocation the system refuses": it is the malformed-halt row above until that mode exists (interpreter allocation checks), and the host row once the mode gives it. A length that does not fit in an `Int`, and a program the checker did not accept, stay on the malformed-halt row. So a stream whose last line is not an end line was cut short. The format changes no exit status, except as Writing and the part on the program's standard error say.

## Writing

A diagnostic object or the end line that Pappaya cannot write makes the exit status 74. The only exception is `pappaya run` once it holds the status of the program it ran: that status stands, as R19's table lets an abort's status stand when its report cannot be written. A native binary has no such exception. An output record that cannot be written is the program's own write failing, which the part on the program's standard error gives.

## Editions

Field names, stage names, `code`, `rule` and `range` follow the edition policy, the Editions part of `editions-v0.md`: within an edition they do not change. `message` wording may change in any release.

## Ranges in editors

Columns count characters, Unicode scalar values, as R16 says. An editor whose protocol counts in another unit, such as UTF-16 code units, converts them.

## Examples

`diagnostics-v1.examples.jsonl` holds one line for each of these, in this order: a strict program refused with a fix, an English program refused, an English program refused with a fix, a core diagnostic at the start of an English program's first file, a run-time abort, a host failure, a usage error, a toolchain error, an internal error, an output record whose text reads like an end line, an output record with no line end, an end line with `stopped` false and an end line with `stopped` true. Each fits the schema. They show the format, not what one run writes.

## The check --json document

Deprecated, and kept byte for byte through 0.0.x. `pappaya check --json FILE` writes its diagnostics to standard output as one JSON document and a line end.

- A strict file gives `{"diagnostics":[...]}`, an empty list when it checks. Each diagnostic has `code`, `rule` (bare, such as `R4`), `message`, `span` (`line`, `col`, `end_line` and `end_col`, counted as `range` is) and, only when there is one, `fix` (`message` and `edits`, each edit a `span` and a `replacement`). The file `program.papx` holding `function main() {`, `    let x = 1;`, `    x = 2;`, `    if 1 {`, `    }` and `}`, one line each, gives:

```
{"diagnostics":[{"code":"E0200","fix":{"edits":[{"replacement":"var","span":{"col":5,"end_col":8,"end_line":2,"line":2}}],"message":"declare `x` with `var`"},"message":"`x` is declared with `let` and cannot change; declare it with `var`","rule":"R4","span":{"col":5,"end_col":6,"end_line":3,"line":3}},{"code":"E0111","message":"a condition must be a Bool, found Int","rule":"R8","span":{"col":8,"end_col":9,"end_line":4,"line":4}}]}
```

- An English program gives `{"refusals":[...]}`, an empty list when it is accepted, holding its first refusal only, even once more are reported, and never a `fix`. Each refusal has `chapter`, `code`, `col`, `file`, `heading` (the text form's first line, which for a core diagnostic keeps its core code and rule, such as `E0105 (R7)`, where the text form shows `E15` (E15.2)), `line`, `message`, `rule` (bare), `sentence` (the sentence's text, on one line as E15.1 writes it) and `shapes` (the nearest forms of a `G0001`, else an empty list). The file `main.pap` holding `To greet:`, `1. Say "a".`, an empty line, `To greet:` and `1. Say "b".`, one line each, gives:

```
{"refusals":[{"chapter":null,"code":"G0006","col":1,"file":"main.pap","heading":"G0006 (E4) at main.pap, sentence 3 (main.pap:4:1): To greet:","line":4,"message":"this name is already defined","rule":"E4","sentence":"To greet:","shapes":[]}]}
```
