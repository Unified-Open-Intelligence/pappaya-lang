# pappaya-cli/tests/run

Shared by `cli.rs` and `fmt.rs` through `mod run;`. Cargo does not build a subfolder as a test of its own.

| File | What it holds |
|---|---|
| `mod.rs` | `pappaya(args)`: the `pappaya` binary run to the end with those arguments, through `command`'s colourless `pappaya()`, its output returned. It needs `command`. |
