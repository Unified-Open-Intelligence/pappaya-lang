# pappaya-cli/tests/digest

Shared by `bench.rs`, `build.rs` and `front_door.rs` through `mod digest;`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `sha256(file)`: the SHA-256 of a file as 64 lowercase hexadecimal digits, from `/usr/bin/shasum -a 256` on macOS and `sha256sum` elsewhere, with its standard input closed; a tool that cannot start or that fails fails the test. |
