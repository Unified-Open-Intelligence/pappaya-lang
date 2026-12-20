# blocked-older

The package `freshness-blocked`, which requires `hex = "<0.4.3"`, with its lockfile on `hex` `0.4.0`: `0.4.3` is resolver-blocked and `0.4.2` is the newest release Cargo takes, so the fixture exception, which names that crate, release and requirement, is not applied while the lockfile holds `0.4.0`. With a stand-in Cargo that fails outside the resolver when it is asked for `0.4.2`, the same lockfile shows a failed fallback probe refuses the run.

| File | What it holds |
| --- | --- |
| `Cargo.toml` | The manifest: one package with a `[workspace]` table of its own, so Cargo never takes it for part of the repository's workspace, a library path that does not exist, since only the resolver reads it, and one dependency, `hex = "<0.4.3"`. |
| `Cargo.lock` | Its lockfile, without Cargo's header: the package and `hex` `0.4.0` from crates.io with its real checksum. |
