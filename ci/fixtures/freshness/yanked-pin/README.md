# yanked-pin

The package `freshness-yanked`, whose lockfile holds `hex` `0.6.0`, a release the recorded index lists as yanked and newer than every stable release. The check reports it behind `0.4.3`, the newest stable, unyanked release, and names it as yanked.

| File | What it holds |
| --- | --- |
| `Cargo.toml` | The manifest: one package with a `[workspace]` table of its own, so Cargo never takes it for part of the repository's workspace, a library path that does not exist, since only the resolver reads it, and one dependency, `hex = ">=0.4"`. |
| `Cargo.lock` | Its lockfile, without Cargo's header: the package and `hex` `0.6.0` with the checksum of the hand-written index line. |
