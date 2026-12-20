# blocked

The package `freshness-blocked`, which requires `hex = "<0.4.3"`, so Cargo cannot take `0.4.3`: the check reports `hex` `0.4.2` as resolver-blocked, with that requirement, Cargo's error and `0.4.2` as the newest resolvable release.

| File | What it holds |
| --- | --- |
| `Cargo.toml` | The manifest: one package with a `[workspace]` table of its own, so Cargo never takes it for part of the repository's workspace, a library path that does not exist, since only the resolver reads it, and one dependency on `hex`. |
| `Cargo.lock` | Its lockfile, without Cargo's header: the package and `hex` `0.4.2` from crates.io with its real checksum. |
