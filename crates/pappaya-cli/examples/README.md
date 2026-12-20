# Gate helpers

| File | What it does |
|---|---|
| `private_packages.rs` | Selects Cargo.toml files at any depth from the Git index, even when Git treats path patterns literally. Reads the manifests as TOML and prints the NUL-separated paths of standalone test packages marked `package.metadata.pappaya.private = true`. An invalid flag stops discovery. |
