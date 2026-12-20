# Contributing to Pappaya

Start with the [guide](docs/guide/README.md) for a language question or the [build instructions](#building-and-testing) for a code change. Everyone taking part follows the [code of conduct](CODE_OF_CONDUCT.md).

## Before you start

Issues and Discussions are disabled here. Questions, bug reports, feature ideas and collaboration requests can start by [private email](mailto:info@uoi.ai). The issue templates cover bug reports, feature requests, language proposals and questions. Use them as [writing prompts](.github/ISSUE_TEMPLATE/README.md). A question needs no fork or pull request.

- **Propose the change first** for anything larger than a typo. If you have no diff yet, email the problem and an example of a successful fix. When you have a small first change, open a draft pull request against `main` before doing the full implementation. A public draft exposes the branch, commits, conversation and attachments. Omit private ticket numbers, customer data, local account names and credentials.
- **Changes to the language** start as a language proposal. An accepted proposal is written into the [specification](spec/pappaya-v0.md) before the implementation changes. The specification is the reference: where the code and the specification disagree, the code is wrong.
- **Security problems** are reported privately, never in a public issue. See [SECURITY.md](SECURITY.md).

## Building and testing

Work from the repository root. For the full check, put `jq` and the [pinned osv-scanner version](ci/osv-scanner.txt) on your PATH. The maintainers handle the two-platform gate and the final GitHub run.

The workspace requires Rust 1.100 or newer. The repository pins Rust 1.100.1 in [`rust-toolchain.toml`](rust-toolchain.toml), and `rustup` installs it with `rustfmt` and Clippy the first time you build. Every change must pass the six steps in [`ci/steps.sh`](ci/README.md). GitHub's workflow runs them only when a maintainer starts it, as the last check on a pull request's head commit before it merges (or on `main`, to refresh the shared Cargo cache), so run them on your own machine:

```bash
ci/steps.sh
```

With [`just`](https://just.systems) installed, `just check` runs the same script, `just gate` runs the local gate, and `just --list` shows every command the repository's `justfile` holds.

The six checks are `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked --release --no-fail-fast`, the conformance run, which must end with `PASS N` for all N `.expect` files, `FAIL 0`, `UNTESTED: none` and `UNTESTED CODES: none`, a check that every test named in [`ci/required-tests.txt`](ci/required-tests.txt) passed exactly once, and a scan of `Cargo.lock` by [`osv-scanner`](https://google.github.io/osv-scanner/), which must find no advisory there and must find the known one in `ci/fixtures/advisory.lock`.

Before a pull request merges, a maintainer runs the local gate, [`ci/gate.sh`](ci/README.md), on its head commit: it checks that commit out afresh and runs the same six steps there on macOS arm64 and in a Linux arm64 container, and writes a private log for the maintainer to verify. When the review and the gate have passed, the maintainer starts [GitHub's workflow](.github/workflows/README.md) on that same commit, which runs the six steps on Linux x86_64: `gh workflow run ci.yml --ref BRANCH -f head=SHA`, with the commit's full SHA, so a run on a branch that has moved on fails at once.

Also check `git diff --check origin/main...HEAD`. The scan needs the osv-scanner release that [`ci/osv-scanner.txt`](ci/README.md) pins, and `jq`, on your `PATH`; on Linux, `ci/osv-scanner.sh FOLDER` downloads it and checks its SHA-256, and on macOS install it yourself, with Homebrew for example. If you add or upgrade a dependency in another lockfile, scan that file too: `osv-scanner scan source --lockfile FILE`. Every exact pin of the product workspace and its checks, with the rule for moving it, is listed under Pins in [`ci/README.md`](ci/README.md).

## Rules of the codebase

1. **No comments.** Code carries no comments of any kind, doc comments included: names, small functions and precise types say what the code does. Command-line help lives in `clap` attributes. A test fails on any comment in a `.rs` or `.papx` file under `crates/`, `spec/`, `conformance/` or `examples/`, on any comment in a Markdown or YAML file under `.github/`, on any comment in the root `README.md` and community files, and on any comment in the scripts and files under `ci/`, the `justfile` and `rust-toolchain.toml`, shell passed to `bash -c` included. In Markdown that means an HTML comment, or the text that opens one anywhere in the file, or a reference definition as a CommonMark parser resolves it, used or not, so `[note]: #` fails while `See a[b]: c.` is ordinary text and the same line inside a code block is code; write links inline. In YAML the test fails closed: a `#` at the start of a line or after whitespace counts, quoted or not, unless it is inside a block scalar (`|` or `>`), and the body of a `run:` block scalar is shell, checked like the scripts under `ci/`; a line that leaves a quote open fails; and a block scalar header with an indentation digit (`|2`, `>1`) or a complex key (`?`) fails, so a value that needs ` #` or those forms is reworded.
2. **No comments in Pappaya programs either.** What a program is for is written in the `README.md` beside it, and the test in rule 1 fails on a comment in any `.papx` file it covers.
3. **A `README.md` in every folder** that names and explains every file in it. A test enforces this for every folder under `crates/`, `spec/`, `conformance/`, `examples/`, `editors/`, `docs/`, `brand/`, `.github/` and `ci/`, and a change is not finished until the READMEs it touches are up to date.
4. **Every rule is tested.** A new or changed rule in the specification comes with conformance tests in [`conformance/`](conformance/README.md) for the programs it accepts and the programs it rejects.
5. **Every statement is true.** A README, document or error message says only what is true of the code at that commit.
6. **No vendored code.** Dependencies come through Cargo.

## Commits and pull requests

- Work on a branch and open a pull request against `main`. Keep each pull request to one purpose, and fill in the template.
- **Sign your commits** with an SSH or GPG key.
- Write commit messages in the [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) style: `feat(cli): ...`, `fix(check): ...`, `docs: ...`, `test: ...`, `refactor: ...`. Mark a breaking change with `!`, as in `feat(syntax)!: ...`.
- **Developer Certificate of Origin.** Contributions from outside UOI come in under the [DCO](https://developercertificate.org/), with no contributor licence agreement. Each of their commits is signed off by the contributor: a person who reviewed every line, never an AI tool. The `Signed-off-by:` line (`git commit -s`) certifies that they have the right to submit it.
- **AI assistance.** Say in the pull request when an AI tool wrote most of the change, and credit it with a `Co-Authored-By:` line. You are responsible for every line you submit.

For an outside contribution, `git commit -S -s` adds both the cryptographic signature and your DCO sign-off. Review the entire diff before signing.

## Review and merging

A maintainer checks the scope, requests missing evidence and names the next step in the pull request. If the request duplicates public work, link that work. If the change is declined, explain why. Preserve private reports and internal planning details outside the public thread.

A maintainer checks the following on the exact proposed commit.

- Every commit is signed. An outside contributor signs off each commit as well.
- Two independent reviewers must clear the change with no blocking findings. The project review covers code comments and every affected README. Fix blockers, record outstanding work privately and give a public summary.
- A clean local gate passes on macOS arm64 and Linux arm64. A maintainer then starts the GitHub workflow on that same commit. If the workflow is unavailable or fails, leave the pull request unmerged.
- Verify the base is current and merge only the reviewed head with `gh pr merge --match-head-commit SHA`. When the base moves, update the branch and repeat the reviews and checks on the new head.

### Changes from forks

Contributors can work in a fork and open a pull request. A maintainer reviews all changes, including scripts, build inputs, dependencies and workflows, before running them. Test in an isolated checkout without private data or credentials. Confirm the change can run with read-only repository access and no secrets. For a fork, a maintainer can place the exact reviewed commit on a temporary branch in this repository for the manual workflow. Verify the fork head, temporary branch, local gate and workflow all identify the same SHA. A changed commit requires a fresh review. Remove the temporary branch once the review ends.

The workflow and the local gate each pass only when every test named in [`ci/required-tests.txt`](ci/required-tests.txt) passed exactly once. Four tests are required.

1. `run_aborts_when_standard_output_is_gone` checks that the interpreter stops with an error when its standard output is gone.
2. `every_program_behaves_the_same_interpreted_and_built` compares the interpreter with native builds for conformance programs, examples, guide programs and edge cases. It runs accepted programs as native binaries and compares refusals with the `build` command’s own refusal. Exit status, output and files must agree.
3. `eval::tests::summing_a_list_by_index_copies_no_list_items_at_any_size` sums lists of 4,000, 8,000, 16,000 and 32,000 items by index. It fails if the interpreter copies any list item or the number of values cloned does not grow in step with the list.
4. `env::tests::each_lookup_compares_at_most_two_names_at_100_000_and_200_000_locals` checks programs with 100,000 and 200,000 locals, each declared and read once. It fails if any lookup compares three or more names.

### What to put on the pull request

A maintainer posts a **gate receipt** as a separate pull request comment after both reviews and all checks pass. Include the full commit SHA, the GitHub run URL, each platform result, the SHA-256 of the original local log, the review outcome and a plain summary of how each finding was resolved. Keep the original local log private. It can contain usernames and local paths. Share only reviewed excerpts with private details removed. A new commit invalidates the receipt. The project lead decides whether to merge. Only an authorized maintainer carries out the merge.

By contributing, you agree that your contribution is licensed under the [Apache License, Version 2.0](LICENSE), or under [MIT No Attribution](LICENSE-MIT-0) for examples, templates and starter projects, which today means the files in `examples/`, `.github/ISSUE_TEMPLATE/` and `.github/pull_request_template.md`. The Pappaya skill in `docs/agents/skill/SKILL.md` is also under MIT-0.
