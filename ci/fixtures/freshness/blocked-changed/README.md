# blocked-changed

The package `freshness-blocked` again, its requirement changed to `hex = "<=0.4.2"`, so `0.4.3` is still blocked but the blocking requirement no longer matches the one in `../exceptions.toml`.

| File | What it holds |
| --- | --- |
| `Cargo.toml` | The manifest: one package with a `[workspace]` table of its own, so Cargo never takes it for part of the repository's workspace, a library path that does not exist, since only the resolver reads it, and one dependency on `hex`. |
| `Cargo.lock` | Its lockfile, without Cargo's header: the package and `hex` `0.4.2` from crates.io with its real checksum. |
