# What you can trust in Pappaya v0

Pappaya checks the language’s static rules before a program runs and stops it if a check fails, but a program that passes can still give the wrong answer.

## Who writes the program

We guard against a person or AI agent working within the language who may be careless or take a shortcut. We do not assume a hostile writer. Run only programs and binaries you trust. A program with file access can change files your account can change.

## What to read

You can skip the strict code. Read the say-back of the parts you care about. Use `pappaya explain` and compare the English with the task. If the command refuses to give an explanation, you have no reading to rely on. See [what a checked program does](pappaya-v0.md#what-a-checked-program-does) and the [known gaps and tests](known-holes.md).

For example, suppose a score of 70 earns merit. A program can pass the checker with either “more than 70” or “at least 70”. Only the second includes 70. Write down the results you expect for 69, 70 and 71 before you run it.

## Reading the result of a run

An exit status tells a shell whether the process succeeded. For a failed run, text can help a person diagnose it, but the status alone cannot identify the cause. A program can even write a line that looks like a diagnostic.

Use `pappaya run --diagnostics json grades.pap` or, for a newly built executable, `PAPPAYA_DIAGNOSTICS=json ./grades`. Read standard error as [version 1 records](diagnostics-v1.md). Validate each line and require one final end record. Its count must equal the number of diagnostic objects. Output records carry program text and never count as diagnostics. A missing, malformed or repeated end record, an inconsistent count or an interrupted stream leaves the result unverified.

| Status | Evidence in a complete stream | What happened |
|---|---|---|
| 1 | An `output` record for the returned error, no diagnostic | The program returned `Err`. |
| 1 | An `internal` diagnostic from the native worker | The worker panicked. |
| 2 | A `run` diagnostic with an `R` code | The program aborted under a language rule. |
| 2 | A `host` diagnostic at native startup | The host refused the program thread. The proposed status 71 is not in use. |
| 2 | An `internal` diagnostic from the interpreter | The interpreter encountered an invalid state. |

For example, a program that returns `Err("missing row")` writes `error: missing row` with a newline inside an output record and ends with count 0. A native worker panic also exits 1, but the end count is 1 and the diagnostic stage is `internal`. Treat that as a compiler or runtime problem, even if the program printed an error first.

## What has to work

A fault in any of these parts can affect the result. Paths in the first column start at the root of this repository. The checks exercise particular cases.

| Part | What a fault could do | What checks it today |
|---|---|---|
| English reader and mapping, `crates/pappaya-english/src/reader.rs` and `crates/pappaya-english/src/map.rs` | Give a sentence the wrong strict meaning. | [English cases](english-conformance/README.md) supply expected readings and refusals. |
| Say-back, `crates/pappaya-english/src/sayback.rs` | Omit an action or change a boundary. | [Read-back tests](../crates/pappaya-english/tests/sayback_words.rs) check that the English maps to the same strict program. [The command](../crates/pappaya-cli/src/commands.rs) checks this before printing an explanation of strict code. |
| Checker, `crates/pappaya-check/src/lib.rs` | Accept a call with the wrong argument type. | The [core suite](../conformance/README.md) tests accepted and refused programs against the rules. |
| Interpreter, `crates/pappaya-interp/src/lib.rs` | Return the wrong value or miss an abort. | The core suite checks expected outcomes. [Native comparisons](../crates/pappaya-cli/tests/native.rs) run programs both ways. |
| Lowering to Rust, `crates/pappaya-rust/src/lib.rs` | Emit the wrong operation or blame the wrong line. | [Lowering tests](../crates/pappaya-rust/tests/lower.rs) check emitted code and source locations. Native comparisons check behavior. |
| Runtime unsafe sites, `crates/pappaya-rt/src/streams.rs` and `crates/pappaya-rt/src/io.rs` | Pass an invalid buffer or path to the system. | The [unsafe sites table](../crates/pappaya-rt/src/README.md) records the conditions for each call. Native cases exercise streams and file operations. |
| Pinned Rust compiler (rustc) and LLVM, toolchain selected in `rust-toolchain.toml` | Change a result when optimizing. | The [gate](../ci/gate.sh) checks the compiler version. Native comparisons exercise the resulting binaries. |
| System linker, invoked through the Rust build in `crates/pappaya-rust/src/build.rs` | Link the wrong library. | [Build tests](../crates/pappaya-cli/tests/build.rs) and native comparisons exercise the linked program. |
| Rust standard library and system C library, used from `crates/pappaya-rt/src/io.rs` | Read the wrong bytes or replace a file on rename. | Native comparisons check file contents. Nothing checks the libraries as a whole. |
| Runtime cache, `crates/pappaya-rust/src/build.rs` | Reuse a damaged runtime. | Build tests damage an entry and check that the runtime is built again. |

We do not trust whatever writes the program.

Use a second judge. Run the program with `pappaya run`, build it with `pappaya build`, then run the binary. Give both runs the same arguments and input in separate copies of the same folder. Compare their output, error messages, exit status and changes to files against each other and against the results you wrote down. Both paths share the English reader and checker, so both can agree on a mistake. Nothing checks that you understand the English the same way the reader does.

## Where the checks run

For a particular change, look for the gate log and workflow result on its pull request. A workflow setting alone counts as “configured, not run”.

| Target or limit | Evidence | Where to check |
|---|---|---|
| macOS arm64 | run before merge on a named machine | The local gate runs on Apple silicon. One such machine is a Mac16,8 with an Apple M4 Pro. Its log names the macOS version and architecture. |
| Linux arm64 | run before merge on a named machine | The same Mac runs the Linux container. Its [startup checks](../ci/container.sh) require Linux and arm64. |
| Linux x86-64 without a run record | configured, not run | The [GitHub workflow](../.github/workflows/ci.yml) targets Ubuntu 24.04. Count a run only for the commit named in its result. |
| Host limits still marked open in the core | not yet enforced | See the [known gaps](known-holes.md) for each affected mode. |
| Windows | not supported | No release check. |

### Assumptions

- The machine, operating system and build tools behave as specified. Nothing checks this in full.
- Only trusted users can write the build inputs and cache. Nothing checks who can change them. See [cache permissions](../SECURITY.md#scope).
- Standard streams stay valid during use. The [closed output test](../crates/pappaya-cli/tests/closed_stdout.rs) exercises a lost reader. Nothing guarantees that another process will keep reading.
- The host supplies enough memory and stack space and returns from system calls. Nothing guarantees these conditions.

## What we do not claim

- A checked program can run forever, exhaust resources or fail. For example, integer overflow can still stop it.
- The checker cannot confine a program to a folder or make hostile code safe.
- The native comparisons cover the programs and inputs tested. They cannot establish agreement for every possible input.
- A successful check says nothing about intent. The program does what its say-back says, not what its task asked.
