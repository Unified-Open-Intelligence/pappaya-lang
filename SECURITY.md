# Security policy

## Reporting a vulnerability

Please do not report a vulnerability in a public issue, pull request or discussion.

Email [info@uoi.ai](mailto:info@uoi.ai) privately. If the repository’s **Security** tab offers **Report a vulnerability**, you can use that private form instead. Remove credentials, personal data and unrelated files from any reproduction.

Include what you found, the steps to reproduce it, the commit you tested and what an attacker could do with it. You will get a reply, and you will be credited in the advisory unless you ask not to be.

## Supported versions

Pappaya has no releases yet. Security fixes go to the `main` branch.

## Scope

See [what you can trust](spec/trust-v0.md) for the checks, the assumptions behind them and the [known gaps](spec/known-holes.md).

Pappaya today is a checker, an interpreter and a compiler, run as commands on your own machine: `pappaya run` runs a program, and `pappaya build` compiles it into a native binary with the Rust compiler and the system linker. Apart from `main`'s return value and exit status, a program reaches standard input and output, command-line arguments and files only through the parameters its `main` asks for. Run only programs and binaries you trust: a program given `Fs` can read and write any file your account can.

Every native binary links Pappaya's runtime. The runtime is written in Rust, and it calls the system C library directly for `read` and `write` on the standard streams and for a rename that never replaces a file (`renamex_np` on macOS, `renameat2` on Linux). The C library is C code that is not memory-safe, and Pappaya's checks do not cover it.

`pappaya build` can cache the compiled runtime. A nonempty `PAPPAYA_CACHE_DIR` selects the cache folder. The default, when available, is `~/Library/Caches/pappaya` on macOS and `$XDG_CACHE_HOME/pappaya` or `~/.cache/pappaya` elsewhere. Anyone who can write that folder can change what later builds link, so keep it writable only by you.

There is no network code, sandbox or package system yet, so Pappaya makes no security claims about them.
