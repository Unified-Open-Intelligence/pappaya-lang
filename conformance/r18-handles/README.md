# conformance/r18-handles

Conformance tests for spec rule R18. Handles: `main` asks the host for `Stdin`, `Stdout`, `Stderr`, `Fs` and the arguments by type; a handle is one shared resource that goes only into a parameter or, by name, an argument; handles and `main`'s parameters take no mode word; host failures come back as `IoError` values; output that cannot be written aborts with R0005. The cases of R19's visibility table (when text written to `Stdout` is delivered) that are about handles are here too. The suite runs them like any other case. `crates/pappaya-cli/tests/visibility.rs` also runs each in both engines with standard output and standard error on one pipe, except that a `closed:` stream is an empty file open only for reading and only the other stream is on the pipe, and runs the probes its README names.

| Files | Kind | What it checks |
|---|---|---|
| `echo-lines.papx`, `echo-lines.expect` | `exit` | `read_line` drops `\n` and `\r\n`, reads a last line without `\n`, then gives `None`; `print` adds a newline. |
| `lone-return-is-kept.papx`, `lone-return-is-kept.expect` | `exit` | A `\r` that is not followed by `\n` stays in the line. |
| `read-all.papx`, `read-all.expect` | `value` | `read_all` gives the rest of standard input exactly, line endings included. |
| `end-of-input.papx`, `end-of-input.expect` | `value` | `read_line` on empty input gives `Ok(None)`. |
| `arguments.papx`, `arguments.expect` | `exit` | A `List[String]` parameter of `main` receives the arguments, hyphens and all; `write` adds no newline. |
| `no-arguments.papx`, `no-arguments.expect` | `value` | With no arguments the list is empty. |
| `standard-error.papx`, `standard-error.expect` | `exit` | `Stdout` and `Stderr` write to their own streams. |
| `handle-passed-down.papx`, `handle-passed-down.expect` | `exit` | A handle given to `main` is passed down as an argument. |
| `handle-shared-across-call.papx`, `handle-shared-across-call.expect` | `value` | A handle is an identity, not a copy: a line a callee reads is gone for its caller. |
| `write-then-read-file.papx`, `write-then-read-file.expect` | `value` | `write_file` creates and then replaces a file; `read_file` reads it back. |
| `rename-file.papx`, `rename-file.expect` | `value` | `rename_file` moves a file it wrote: the new name reads back its bytes, and the old name is gone. |
| `rename-onto-a-file.papx`, `rename-onto-a-file.expect` | `value` | `rename_file` onto a file that exists is `Err(IoError.Failed(to))`, and both files read back unchanged. |
| `rename-missing-file.papx`, `rename-missing-file.expect` | `value` | `rename_file` of a missing file is `Err(IoError.NotFound(from))`, even when `to` exists, since a missing source is the first failure that applies. |
| `own-rename-file.papx`, `own-rename-file.expect` | `value` | R11: a program's own `function rename_file` is the one its calls reach, since `rename_file` was added after the reserved list. |
| `same-file-two-spellings.papx`, `same-file-two-spellings.expect` | `value` | `notes.txt` and `./notes.txt` are one file. |
| `write-into-missing-folder.papx`, `write-into-missing-folder.expect` | `value` | Writing into a folder that does not exist is `Err(IoError.NotFound(path))`. |
| `missing-folder-then-up.papx`, `missing-folder-then-up.expect` | `value` | `missing/../notes.txt` goes through `missing`, so it is `NotFound` when `missing` does not exist. Unix only (`platform: unix`). |
| `file-with-trailing-slash.papx`, `file-with-trailing-slash.expect` | `value` | A file named with a trailing `/` is `Failed`: a file is not a folder. Unix only (`platform: unix`). |
| `up-from-a-file.papx`, `up-from-a-file.expect` | `value` | `notes.txt/..` is `Failed`: a path cannot go through a file. Unix only (`platform: unix`). |
| `absolute-path.papx`, `absolute-path.expect` | `value` | An absolute path reaches the host's file system as written (`/dev/null` reads as empty). Unix only (`platform: unix`). |
| `empty-path.papx`, `empty-path.expect` | `value` | An empty path names no file: `Err(IoError.NotFound(""))`. |
| `missing-file.papx`, `missing-file.expect` | `value` | Reading a missing file is `Err(IoError.NotFound(path))`, carrying the path as written. |
| `match-io-error.papx`, `match-io-error.expect` | `value` | `IoError` is a choice a program can match on. |
| `closed-output.papx`, `closed-output.expect` | `abort` | Writing to a stream the host cannot deliver aborts with R0005 at the call. |
| `held-output-keeps-its-order.papx`, `held-output-keeps-its-order.expect` | `exit` | Text written to `Stdout`, which may be held, arrives whole and in program order. |
| `lines-on-a-terminal.papx`, `lines-on-a-terminal.expect` | `exit` | Two lines and a part-line arrive in order. Given an argument, it waits forever with no handle operation after its second line; `visibility.rs` runs it that way with both streams on a terminal and requires both complete lines, `one` and `two`, to arrive while it waits, and runs it without one on a terminal for every byte. |
| `prompt-before-input.papx`, `prompt-before-input.expect` | `exit` | Text written before a `Stdin` read is delivered before the read; `visibility.rs` writes the answer to a piped standard input only after the prompt has arrived on the pipe both other streams share. |
| `output-before-error-stream.papx`, `output-before-error-stream.expect` | `exit` | Text written to `Stdout` is delivered before a later `Stderr` write, so on one pipe the two streams interleave in program order. |
| `output-before-file.papx`, `output-before-file.expect` | `exit` | Text written to `Stdout` around a file write and a file read keeps its order; on Unix `visibility.rs` makes `note.txt` a named pipe, so each file operation waits until the test has seen the output written before it. |
| `undelivered-output-at-first-write.papx`, `undelivered-output-at-first-write.expect` | `abort` | Three stdout writes (`a`, `b`, then the sum), with a computation between the second and the third, to a stream that refuses them: R0005 is reported at the first write (`at: 2:5`). |
| `undelivered-output-after-delivered-output.papx`, `undelivered-output-after-delivered-output.expect` | `exit` | Prints, reads a line, prints again. On Unix `visibility.rs` gives it a standard output file with room for the first print only (a file-size limit, `SIGXFSZ` ignored), so the first print is delivered and R0005 is reported at the second. |
| `undelivered-output-before-overflow.papx`, `undelivered-output-before-overflow.expect` | `abort` | A print that cannot be delivered outranks a later overflow: R0005 at the print, not R0001. |
| `output-not-open.papx`, `output-not-open.expect` | `exit` | Run as given, it writes to both streams and ends with `Err`; on Unix `visibility.rs` also runs it with standard output not open and standard error alone on the pipe, where the printed text is discarded and status 1 stands. |
| `handle-in-local.papx`, `handle-in-local.expect` | `error` | A handle cannot be copied into a local. |
| `handle-returned.papx`, `handle-returned.expect` | `error` | A handle type cannot be a function's result type. |
| `handle-in-record.papx`, `handle-in-record.expect` | `error` | A handle type cannot be a field's type. |
| `handle-in-list.papx`, `handle-in-list.expect` | `error` | A handle type cannot be a type argument. |
| `handle-compared.papx`, `handle-compared.expect` | `error` | A handle cannot be compared. |
| `handle-argument-not-named.papx`, `handle-argument-not-named.expect` | `error` | A handle argument must be the name of a handle parameter, not any expression of a handle type (E0122). |
| `handle-asked-twice.papx`, `handle-asked-twice.expect` | `error` | `main` asks for each handle type at most once (E0124). |
| `arguments-asked-twice.papx`, `arguments-asked-twice.expect` | `error` | `main` asks for the arguments at most once (E0124). |
| `main-parameter-with-mode.papx`, `main-parameter-with-mode.expect` | `error` | A handle parameter of `main` has no mode word (E0123). |
| `arguments-with-mode.papx`, `arguments-with-mode.expect` | `error` | `main`'s arguments parameter has no mode word either (E0123). |
| `handle-parameter-with-mode.papx`, `handle-parameter-with-mode.expect` | `error` | A handle parameter of any function has no mode word (E0123). |
| `io-error-redefined.papx`, `io-error-redefined.expect` | `error` | `IoError` is a built-in name (E0113). |
| `handle-name-redefined.papx`, `handle-name-redefined.expect` | `error` | A handle type name is a built-in name (E0113). |
