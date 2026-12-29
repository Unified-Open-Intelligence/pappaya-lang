# workflows

The GitHub Actions workflows.

| File | What it does |
| --- | --- |
| `ci.yml` | One job on GitHub's `ubuntu-24.04` runner (Linux x86_64) that runs only when a maintainer starts it (`workflow_dispatch`); no push and no pull request starts it. A maintainer starts it on a pull request's head commit after the review and the local gate have passed on that commit, as the last check before it merges: `gh workflow run ci.yml --ref BRANCH -f head=SHA`, where the one input, `head`, is required and is the full 40-character SHA expected at the tip of `BRANCH`. `main` needs no run after a merge, since a pull request merges only from a head that contains `main`, so the merged tree is the tree the run tested; a maintainer starts it on `main`, with `head` set to `main`'s new commit, only after a merge that changes `Cargo.lock` or `rust-toolchain.toml`, so runs on other branches, which restore `main`'s cache when one exists and never save one, can start from a cache built with the current dependencies and toolchain; a run that finds no cache builds from scratch. It checks out the commit GitHub recorded as the branch's tip when the run was started (`github.sha`), not a merge commit, with `actions/checkout` v7.0.1, keeping no credentials; prints the expected and checked-out commits and fails unless `git rev-parse HEAD` is `head`, so a run on a branch that moved before it started fails at that step; installs the toolchain `rust-toolchain.toml` pins and prints `rustc --version`; restores the Cargo cache with `Swatinem/rust-cache` v2.9.3, which saves a new cache only from a run on `main`; installs the osv-scanner release `ci/osv-scanner.txt` pins with `ci/osv-scanner.sh`, which checks the downloaded binary's SHA-256 against that file, into the runner's temporary folder and adds it to `PATH`; and runs `ci/steps.sh`, the six steps of `ci/README.md`, under `bash` with `pipefail`. Each action is pinned to a full commit SHA, and its version is in the step's name. The workflow's token has no permissions but reading the repository's contents. A run started on a branch cancels a run of the same branch still in progress. The job stops after 30 minutes. |
| `freshness.yml` | Runs every Monday at 06:17 UTC and on manual dispatch. The job checks pinned crates, Rust and GitHub Actions on Ubuntu 24.04. It has read access to repository contents and a 10-minute limit. |

## Reading the freshness check

Open **Actions → Freshness** and select the run for the commit you are reviewing.
The job summary shows the commit and the result. The log lists individual pins,
Cargo's resolver errors and any exceptions. If the report is incomplete, inspect
the failing step before drawing conclusions. A lookup failure or a missing
summary fails the job. The workflow leaves the repository unchanged.

Run `ci/freshness.sh` from the repository root to repeat the comparison against
current releases. The result can change as registries update. See the
[check reference](../../ci/README.md) for inputs and exit codes.

## Dependency exceptions

These are the exact constraints in the [exception file](../freshness-exceptions.toml).
Each row covers one dependency path. Different versions of a crate can coexist
in [Cargo.lock](../../Cargo.lock).

| Crate | Locked on this path | Blocked release | Blocking requirement |
| --- | --- | --- | --- |
| object | `0.39.1` | `0.41.1` | `ar_archive_writer v0.5.5 requires object = "^0.39"` |
| unicode-security | `0.1.3` | `0.1.4` | `ra-ap-rustc_unicode v0.193.0 requires unicode-security = "=0.1.3"` |
| windows-link | `0.2.1` | `0.101.0` | `windows-sys v0.61.2 requires windows-link = "^0.2.1"` |
| windows-sys | `0.61.2` | `0.101.0` | `stacker v0.1.25 requires windows-sys = ">=0.60.0, <0.62.0"` |

The check applies an exception only when the crate, blocked release and
requirement match and Cargo cannot resolve a newer version than the one locked
on that path. A change to the release or requirement makes the exception lapse.
The vulnerability scan still runs separately in CI.

The `approval` field links to this record. The owner must sign off on the exact
list at the candidate commit before release. A passing check establishes only
that the pins met the freshness rules at the time of the run.
