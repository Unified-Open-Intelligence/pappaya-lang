# runtime-dependency

A manifest that breaks the runtime rule: `pappaya-rt` ships inside every program `pappaya build` makes, so it may have no production dependency.

| File | What it holds |
| --- | --- |
| `Cargo.toml` | A package named `pappaya-rt`, like `crates/pappaya-rt/Cargo.toml`, with one production dependency, `libc` `0.2` for `cfg(unix)` targets only, and one dev-dependency, `regex` `1`. Its empty `[workspace]` table keeps Cargo from taking it for a member of the repository's workspace, so `cargo metadata --no-deps` reads it alone and needs no source file. `dependency_rules.rs` reads its dependencies with `cargo metadata` and must list `libc (normal, cfg(unix))` as its one production dependency and `regex (dev)` as its one dev-dependency, so dev-dependencies are counted apart. |
