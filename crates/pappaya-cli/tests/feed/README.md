# pappaya-cli/tests/feed

Shared by `bench.rs`, `cli.rs`, `closed_stdout.rs`, `english.rs`, `fmt.rs` and `inlined_aborts.rs` through `mod feed;`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `output(child, input)`: writes `input` to a started child's standard input from a thread of its own, closes it, and returns the child's output once the child ends, so the test judges the child by its exit status and output. A child may stop reading before the end of its input, such as a program that reads only its first line. If it ends while bytes are still being written, the write fails with `BrokenPipe`; if every byte already fit in the pipe before it ended, the write succeeds even though bytes were left unread. `ignore_broken_pipe(written)` takes `BrokenPipe` as the child having stopped reading and passes every other result through unchanged, so any other write error still fails the test. Because the input is written while the output is read, an input and an output that are each larger than a pipe buffer cannot block each other. `bench.rs` tests both functions: a child that exits before reading 4 MiB of input, more than the default pipe buffer on macOS and Linux, is judged by its status and output, and only `BrokenPipe` is let through. |
