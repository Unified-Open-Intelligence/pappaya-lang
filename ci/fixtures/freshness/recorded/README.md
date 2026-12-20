# recorded

Responses recorded from crates.io, static.rust-lang.org and api.github.com on 15 December 2026 (Eastern Time), trimmed to what the check reads, with the hand-written lines `index/3/h/README.md` names. The tests of `ci/freshness.sh` put stand-ins for `curl` and `gh` first on `PATH` that print these files for the URLs and API paths they record, and give Cargo a `config.toml` that replaces crates.io with `index` as a local registry.

| File | What it holds |
| --- | --- |
| `index` | The crates.io index in its own layout, for the two crates the fixtures lock; its `README.md` says more. |
| `channel-rust-stable.toml` | The lines of `https://static.rust-lang.org/dist/channel-rust-stable.toml` the check reads: its date and the `[pkg.rust]` table, whose version is `1.100.1`. |
| `repos.actions.checkout.releases.latest.json` | `repos/actions/checkout/releases/latest`: tag `v7.0.1`, neither a draft nor a pre-release. Each file here is the API path with `/` as `.`, trimmed to the fields the check reads. |
| `repos.actions.checkout.commits.v7.0.1.json` | `repos/actions/checkout/commits/v7.0.1`: the commit `3d3c42e5aac5ba805825da76410c181273ba90b1`, the one the real workflows pin. |
| `repos.actions.checkout.commits.v7.0.0.json` | `repos/actions/checkout/commits/v7.0.0`: the commit `9c091bb21b7c1c1d1991bb908d89e4e9dddfe3e0`. |
