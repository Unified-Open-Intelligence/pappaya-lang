# empty-index

The package `freshness-empty`, whose lockfile holds `hey` `1.0.0`, a crate whose recorded index entry is empty. The check refuses it with exit 2, since an empty answer is not a list of releases.

| File | What it holds |
| --- | --- |
| `Cargo.toml` | The manifest: one package with a `[workspace]` table of its own, so Cargo never takes it for part of the repository's workspace, a library path that does not exist, since only the resolver reads it, and one dependency, `hey = "1"`. |
| `Cargo.lock` | Its lockfile, without Cargo's header: the package and `hey` `1.0.0` with a placeholder checksum, never read. |
