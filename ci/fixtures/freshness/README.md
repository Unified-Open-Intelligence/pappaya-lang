# freshness

What `ci/freshness.sh` runs on in its tests, with no network: three inputs, each one release behind; resolver-blocked lockfiles, with and without an exception, with the blocking requirement changed, behind the newest release Cargo takes, and blocked in the second form of Cargo's error; pins ahead of the stable line; an empty index entry; a workflow in the YAML forms the check refuses; and the recorded responses every lookup reads. `freshness.rs` asserts the exact report of each. Nothing here is part of the build.

| File | What it holds |
| --- | --- |
| `behind` | A package whose lockfile holds `hex` `0.4.2`, one release behind the newest stable, `0.4.3`, which its requirement takes; its `README.md` says more. |
| `blocked` | A package whose requirement `hex = "<0.4.3"` excludes the newest stable release, so its lockfile's `hex` `0.4.2` is resolver-blocked; its `README.md` says more. |
| `blocked-changed` | The same package with its requirement changed to `hex = "<=0.4.2"`, which still blocks `0.4.3` but no longer matches the exception; its `README.md` says more. |
| `blocked-older` | The `blocked` package with its lockfile on `hex` `0.4.0`, behind `0.4.2`, the newest release Cargo takes, so the exception is not applied; a stand-in Cargo that fails outside the resolver on `0.4.2` shows a failed fallback probe is refused. Its `README.md` says more. |
| `feature-blocked` | A package that asks `hex` for the feature `benchmarks`, which only `0.4.0` has, so Cargo's error takes its second form, `failed to select a version for hex.`; its `README.md` says more. |
| `yanked-pin` | A lockfile on `hex` `0.6.0`, a yanked release newer than every stable one; its `README.md` says more. |
| `pre-release-pin` | A lockfile on `hex` `0.5.0-alpha.1`, a pre-release ahead of the stable line; its `README.md` says more. |
| `empty-index` | A lockfile on `hey`, whose recorded index entry is empty, which the check refuses; its `README.md` says more. |
| `exceptions.toml` | One exception in the form `.github/freshness-exceptions.toml` takes: `hex`, version `0.4.3`, the requirement `freshness-blocked v0.1.0 requires hex = "<0.4.3"` and a placeholder URL used only by offline tests. With `blocked` it passes; with `blocked-changed` it lapses; with `blocked-older` it is not applied. |
| `old-toolchain.toml` | A toolchain file in the form of `rust-toolchain.toml`, pinning `1.100.0`, the stable release before the newest, `1.100.1`. Named so that rustup never takes it for a toolchain file. |
| `old-action.yml` | A workflow whose one `uses:` names `actions/checkout@v7.0.0`, an older release tag of the action the real workflows use; the newest release is `v7.0.1`. |
| `hidden-actions.yaml` | A workflow, valid for `actionlint`, with one action in each form the check refuses, `- { uses: ... }` and `- "uses": ...`, and one in the form it reads; the check refuses it and names both hidden lines, and `dependency_rules.rs` finds the same two. |
| `recorded` | The recorded responses of crates.io, static.rust-lang.org and api.github.com that the stand-in `curl` and `gh` of `freshness.rs` print, and the index Cargo reads as a local registry that replaces crates.io; its `README.md` names each. |
