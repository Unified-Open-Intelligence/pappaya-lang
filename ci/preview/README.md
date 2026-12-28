# Verify a private preview

There is no public release or approved signing key here. The checkout keeps the installer disabled. You can try the complete process on macOS arm64 (`aarch64-apple-darwin`) or GNU/Linux arm64 (`aarch64-unknown-linux-gnu`, tested in the Debian gate container). Use a native shell, a private home folder, Bash and the system OpenSSL at `/usr/bin/openssl`. The installer makes no network requests.

## Try it from a checkout

From the repository root, with the [build prerequisites](../../CONTRIBUTING.md#building-and-testing) and the locked crates already cached, run this one command.

```bash
bash ci/preview/rehearse.sh
```

It builds the CLI and makes a signed local release folder. It pins an independent installer copy to a disposable public key and the checkout commit. It then installs into two temporary homes, runs [initials.pap](../../examples/initials.pap) both ways and tests refusals and recovery. It removes its homes, fixture, installer copy and keys on exit. Cargo keeps its usual build cache. The reported version comes from the actual CLI. This rehearsal gives no permission to sign a release, tag a commit or make anything public.

## Install a signed folder

Use this step only when the publisher has separately provided an authenticated installer and identified the expected commit. Obtain the installer through the trusted source channel, separately from the release. Inspect its `trusted_key` and `trusted_commit` against the values you got through that channel. Never use an installer or key supplied by the release folder. The unconfigured file in this checkout will refuse the command.

With the trusted file saved as `$HOME/Trusted/install.sh` and the local folder named `pappaya-preview` under Downloads, run it as yourself, outside the release folder.

```bash
/bin/bash "$HOME/Trusted/install.sh" "$HOME/Downloads/pappaya-preview"
```

The installer first verifies the detached RSA-3072 signature over the manifest using SHA-256. It checks the target, commit, clean source state and SHA-256 of each staged file. The staged CLI must report the expected version and exit successfully before the installer changes the active copy. It switches the CLI, notices and [agent kit](../../docs/agents/README.md) together by renaming a single link. An identical installation stays in place. If a file goes missing, rerun the command with the signed folder. Older complete folders remain under `$HOME/.pappaya-preview`. The installer leaves shell startup files and agent settings alone.

Check the printed commit and version. Only the disposable rehearsal installer can be pinned to a `modified` checkout. The rehearsal checks that both a mismatched source state and a failed version command leave the current installation unchanged. For this shell, add the verified CLI to your path and try the [preview demo](../../README.md#one-minute-demo).

```bash
export PATH="$HOME/.pappaya-preview/current/bin:$PATH"
pappaya --version
```

The two kit files are together in `$HOME/.pappaya-preview/current/kit/pappaya`. Read both before copying them into a project. `SKILL.md` uses MIT-0 and `llms.txt` follows the specification under Apache-2.0.

Checking, explaining and running a program need no Rust. Native builds need the [pinned Rust toolchain](../../rust-toolchain.toml) through rustup and a system linker, such as the one in Xcode Command Line Tools on macOS or the system C toolchain on Linux. The installer prints a rustup command if the compiler is missing. It never installs Rust. With the prerequisites available, try this from a fresh folder holding `initials.pap`.

```bash
pappaya check initials.pap
pappaya explain initials.pap
pappaya run initials.pap Unified Open Intelligence
pappaya build initials.pap -o initials
./initials Unified Open Intelligence
```

Both runs print `UOI`.

## Make the unsigned folder

```bash
bash ci/preview/package.sh target/private-preview
```

Use a fresh output path. The builder requires Git, the installed Rust pin, a linker, the standard crates.io archive cache and the tools in the scripts. It checks the generated reference against its sources and CLI help, verifies the source list, and checks that the skill gives the reference's byte count and chapter headings. Each named test must pass exactly once. A missing or skipped test stops packaging. The builder then builds the native target offline with the lockfile and writes seven files plus `manifest`. The first six lines are the format, target, version, full source commit, checkout state and Rust pin. Each following line gives a SHA-256 and a fixed relative filename. Signing would add `manifest.sig`. Keep the trusted installer separate.

| File | What it does |
|---|---|
| `package.sh` | Builds the CLI, collects the kit, licences and notices, then writes the unsigned manifest. |
| `notices.sh` | Selects the CLI's normal dependencies for this target, excluding proc macros, build and test dependencies. It checks the cached archives against `Cargo.lock`, copies their licence and attribution texts, and includes the [Unicode data notice](../../crates/pappaya-english/src/README.md#unicode-data). The inventory covers locked packages. |
| `install.sh` | Verifies the staged bytes with the pinned public key and commit and activates a complete folder. The checked-in pins are intentionally empty. |
| `rehearse.sh` | Tests the local package, notices, signed install, repeat install, repair, refusal cases and clean-home demo with and without access to Rust. Only this test generates keys. |
