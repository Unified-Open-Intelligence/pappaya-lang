# pre-release-pin

The package `freshness-pre-release`, whose lockfile holds `hex` `0.5.0-alpha.1`, a pre-release ahead of the stable line. The check reports it behind `0.4.3`, the newest stable release, and names it as a pre-release.

| File | What it holds |
| --- | --- |
| `Cargo.toml` | The manifest: one package with a `[workspace]` table of its own, so Cargo never takes it for part of the repository's workspace, a library path that does not exist, since only the resolver reads it, and one dependency, `hex = ">=0.4.3, <=0.5.0-alpha.1"`. |
| `Cargo.lock` | Its lockfile, without Cargo's header: the package and `hex` `0.5.0-alpha.1` with the checksum of the hand-written index line. |
