# pappaya-cli/tests/system-libraries

The libraries a program `pappaya build` makes may name, one file per target, read by `clean_folder.rs`. Each line is one entry exactly as the target's tool lists it for a built binary, with what changes from run to run left off. On macOS, `otool -L` prints the dynamic libraries the binary's load commands name; from macOS 11 these live in the system's shared library cache, not as files on disk. A line here is the path it prints, without its `(compatibility version ...)` part. On Linux, `ldd` prints each shared library the dynamic loader resolves for the binary, with the kernel's `linux-vdso.so.1` and the loader itself. A line here is what it prints, without the load address. The test runs the tool in the binary's own clean folder, under the same stripped environment the binary runs in. An entry not listed here, or one whose path, followed through its links, lies inside the checkout or the runtime cache, fails the test.

An entry changes only in a reviewed pull request that records the tool's output for the built programs: `clean_folder.rs` writes it to standard error as `clean folder:` lines, on each platform the gate runs.

| File | What it holds |
|---|---|
| `aarch64-apple-darwin.txt` | macOS on Apple silicon: `/usr/lib/libSystem.B.dylib`, the system library every macOS program loads. |
| `aarch64-unknown-linux-gnu.txt` | Linux arm64 with glibc, as in the gate's container: the kernel's `linux-vdso.so.1`, `libgcc_s.so.1`, `libc.so.6` and the dynamic loader `/lib/ld-linux-aarch64.so.1`. |
