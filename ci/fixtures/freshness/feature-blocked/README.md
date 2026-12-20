# feature-blocked

The package `freshness-feature`, which asks `hex` for the feature `benchmarks`. Only `hex` `0.4.0` has it, so Cargo cannot take `0.4.3` or `0.4.2`, and its error takes the form `failed to select a version for hex.`, with the requirement `^0.4` and the missing feature as its reason. The check reads the blocking requirement from that form and finds `0.4.0`, the locked release, as the newest Cargo takes.

| File | What it holds |
| --- | --- |
| `Cargo.toml` | The manifest: one package with a `[workspace]` table of its own, so Cargo never takes it for part of the repository's workspace, a library path that does not exist, since only the resolver reads it, and one dependency, `hex` `0.4` with the feature `benchmarks`. |
| `Cargo.lock` | Its lockfile, without Cargo's header: the package and `hex` `0.4.0` from crates.io with its real checksum. |
