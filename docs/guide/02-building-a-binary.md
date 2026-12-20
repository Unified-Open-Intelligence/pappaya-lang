# Building a binary you can hand to someone else

In chapter 1 you built the sum program into a native executable, a binary. In this chapter you give the binary a name of your own, see that it runs with no Pappaya and no Rust, and find out what it needs from the machine and where its size is recorded.

You need the same tools as in chapter 1: the `pappaya` command, and the pinned `rustc` to build.

## Naming the binary

Make a new, empty folder, and save chapter 1's program in it as `example.pap`:

```pap
Start the total at 0.
For each number from 1 to 10:
1. Add the number to the total.
Say the total.
```

This time, build it with `-o` and a name:

```command
pappaya build example.pap -o adder
```

`-o` is short for output. The build prints nothing, and it leaves exactly one new file in the folder: the binary, named `adder`. Run it from that folder with `./adder`. It prints:

```stdout
55
```

It exits with status:

```status
0
```

## Running it with no Pappaya and no Rust

The binary is a program of its own: it runs where neither `pappaya` nor `rustc` can be found, so the person you hand it to needs neither.

On macOS and Linux, the guide's test checks this for every example whose `command` block builds it, `adder` included. It copies the binary alone, with any files the example gives, into a new folder outside the repository. It runs it there with an empty environment, as `env -i` makes it, in which only three things are set: a home folder and a temporary folder, both new and empty, and a `PATH` that names one more new folder, which holds only `sh`. So neither `rustc` nor `pappaya` can be found. There, too, the binary must give what the blocks above show.

## The name it gets without `-o`

Build the same program in a new folder, this time without `-o`:

```pap
Start the total at 0.
For each number from 1 to 10:
1. Add the number to the total.
Say the total.
```

It is built with:

```command
pappaya build example.pap
```

Without `-o`, the binary is named after the program's file, without the `.pap` ending: `example.pap` gives `example`. It is the only new file in the folder. Run it with `./example`. It prints:

```stdout
55
```

It exits with status:

```status
0
```

If `example` already exists, the default build stops with status 64 and leaves it alone. To rebuild, name the file you want to replace with `-o example`. To keep it, choose a free name with `-o`. Check that name first. An explicit output can replace a file even if it holds your data.

## What the binary needs from the machine

A binary is built for the operating system and the processor of the machine that builds it, and the person you hand it to needs the same pair. A binary built with macOS on Apple silicon, an arm64 processor, needs macOS on Apple silicon; one built with Linux on arm64, with the GNU C library, needs Linux on arm64 with that library. Those two targets, `aarch64-apple-darwin` and `aarch64-unknown-linux-gnu`, are the ones the repository's tests cover. `pappaya build` cannot build for another machine yet; the page [Coming later](coming-later.md) lists that.

The libraries a built program may name are listed, one list for each of those two targets, in [`crates/pappaya-cli/tests/system-libraries`](/crates/pappaya-cli/tests/system-libraries/README.md); for macOS on Apple silicon, the list is [`aarch64-apple-darwin.txt`](/crates/pappaya-cli/tests/system-libraries/aarch64-apple-darwin.txt). On each of the two, a test of the repository builds chapter 1's program, lists its libraries with `otool -L` on macOS or `ldd` on Linux, and fails if the list names a library that is not on the target's own list. The check reads what that tool lists, not what the binary loads while it runs.

## How large the binary is

This page does not print the binary's size, because a number written here could go out of date whenever the compiler changes. The size is measured and recorded instead:

- The row file [`bench/rows/size/chapter-one-sum.row`](/bench/rows/size/chapter-one-sum.row) says what is measured: chapter 1's program, built with `pappaya build` and no flag but the output name.
- The results file [`bench/results/2026-12-17-be4fa87.txt`](/bench/results/2026-12-17-be4fa87.txt) gives the size in bytes under `row size/chapter-one-sum`, with the commit it was measured at, the machine that built it and its target, `aarch64-apple-darwin`.

[`bench/README.md`](/bench/README.md) explains how a size is measured, and how to measure it again on your own machine.

## Telling someone what the binary does

The person you hand the binary to can run it, but they also need to know what it does. Run `pappaya explain example.pap` in the folder that holds the program: it checks the program and then says it back in exact English, by fixed rules and with no AI. Give them what it prints with the binary.
