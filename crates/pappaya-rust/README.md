# pappaya-rust

The first compiler back end lowers the resolved program that `pappaya-check` returns into one Rust source file with a source map back to the Pappaya program, and builds a native binary from it by calling `rustc` directly, with no Cargo and no network.

The interpreter stays the oracle: every built program must give exactly the output, errors and exit status that `pappaya run` gives, and `crates/pappaya-cli/tests/native.rs` checks that on every conformance program, example and guide example.

| Entry | What it is |
|---|---|
| `Cargo.toml` | Crate manifest. Depends on `pappaya-check` (the resolved program), `pappaya-diag` (spans), `pappaya-english` (the sentences an English program's map quotes and a rustc refusal names) and `sha2` (the runtime key and the seal, SHA-256; the workspace builds it at `opt-level = 3` in the dev profile, so a debug build hashes the toolchain quickly); the tests also use `pappaya-syntax` and `pappaya-rt`. Its build script is `pin.rs`. |
| `pin.rs` | The build script. It reads `channel` in the `[toolchain]` table of the workspace's `rust-toolchain.toml` as a TOML string on one line, basic (`"1.100.1"`, escapes read) or literal (`'1.100.1'`), which must be a release such as `1.100.1`; any other value, a multi-line string, a missing or repeated `channel`, or a table header it cannot read fails the build with a message naming the file and the problem. It also reads Cargo's `TARGET`, and compiles both into the crate as `PAPPAYA_PINNED_RELEASE` and `PAPPAYA_HOST` (`build::PINNED_RELEASE` and `build::HOST`), so an installed `pappaya` carries its pin and host and never reads `rust-toolchain.toml` to learn them. It runs again when `rust-toolchain.toml` changes. |
| `src` | The lowering and the build. |
| `tests` | Lowering and source-map tests, and the embedded runtime held equal to `pappaya-rt`. |

A build runs only the pinned `rustc`, the release `rust-toolchain.toml` names, for the host `pappaya` was built for, from the user's rustup root (`RUSTUP_HOME`, else `.rustup` in the home folder); it runs no `rustup` and no `rustc` from `PATH` or `RUSTC`. `pappaya build --allow-other-rustc` builds with the `rustc` that `RUSTC` names, or else the first on `PATH`, instead. A native build also needs the linker that `rustc` calls (`cc`; on macOS, the one the Xcode command line tools install). Nothing else is needed, and no network. It is built and tested on macOS on Apple silicon.

## What the compiler chooses

- **Move or clone.** A last use can take ownership of a value. If a later use still needs it, lowering can clone it instead. A move that leaves a later use without a value makes `rustc` reject the generated Rust. In that case `pappaya build` exits with status 70.
- **Borrow or copy.** A read can borrow a place or copy a value of a copyable type. An invalid borrow also makes `rustc` reject the build with status 70. An unnecessary copy or clone can compile and still cost time.
- **Unreachable statements and arms.** Lowering omits code it determines cannot run. If it drops a reachable arm, the remaining Rust can still compile. The comparison with the interpreter in `crates/pappaya-cli/tests/native.rs` catches a difference only when a tested program and input expose it.
- **Compiler recursion.** Lowering sets Rust's `recursion_limit` from the size of the declared types and the widest settled type. `tests/lower.rs` checks the emitted limit on a fixed example. A limit too low for a particular build can make `rustc` reject it with status 70. This limit applies while compiling Rust.
