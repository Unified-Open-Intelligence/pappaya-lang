# Gate helpers

| File | What it does |
|---|---|
| `private_packages.rs` | Reads tracked Cargo manifests as TOML and prints the NUL-separated paths of standalone test packages marked `package.metadata.pappaya.private = true`. An invalid flag stops discovery. |
