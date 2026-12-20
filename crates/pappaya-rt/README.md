# pappaya-rt

The runtime of a built Pappaya program. `pappaya build` compiles these sources, with no other dependency, into a small Rust library that every generated program links against, so a native binary behaves exactly as `pappaya run` does: the same output, the same aborts with the same messages and places, the same exit statuses (spec R1, R15, R17 to R19).

A built program does not get this crate from Cargo: `pappaya-rust` embeds the sources as text (`crates/pappaya-rust/src/runtime.rs`) and compiles them with rustc on the first build, caching the library. `pappaya` itself links the crate, through the interpreter and the command line, for `Reason`, `Operation` and `said_abort`, so `pappaya run` words an abort as a built program does, and for `move_file`, with `MoveFailure` and `RenamePath`, so the interpreter's `rename_file` makes the same move as a built program's. This crate exists so the same files are also built, linted and tested by Cargo.

| Entry | What it is |
|---|---|
| `Cargo.toml` | Crate manifest, library `pappaya_rt`. No dependencies; the tests use `pappaya-interp` to compare printed values. |
| `src` | The runtime. |
| `tests` | Printed values against the interpreter's, checked arithmetic, a `List`'s drops, and how a program starts. |

The runtime is built and tested on macOS on Apple silicon. It uses only the Rust standard library, and on Unix the C library's `read` and `write`, which `src/streams.rs` declares itself in an `unsafe extern "C"` block and calls on the borrowed standard streams, and its move that never replaces a file, `renamex_np` on macOS and `renameat2` on Linux, which `src/io.rs` declares the same way; the C library is the one the standard library already links.
