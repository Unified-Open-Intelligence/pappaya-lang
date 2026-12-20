# A first program

In this chapter you write a short program in English, check it, run it, and build it into a program of its own. Then you make a mistake on purpose and read what Pappaya says about it.

## What you need

You need the `pappaya` command; the README at the top of the repository shows how to install it. That is enough to check and run a program.

To build a program you also need Rust's compiler, `rustc`, at the one release Pappaya is pinned to: the release that the file `rust-toolchain.toml`, at the top of the repository, names. Install it with rustup by running `rustup toolchain install` in your copy of the repository. When that release is missing, `pappaya build` stops and prints the command that installs it. `rustc` in turn needs a linker; on macOS, the Xcode command line tools install one.

## Writing the program

Make a new, empty folder. In it, make a file named `example.pap`: a program in English is a plain text file whose name ends in `.pap`. Write these four lines in it:

```pap
Start the total at 0.
For each number from 1 to 10:
1. Add the number to the total.
Say the total.
```

Before running it, ask Pappaya to check it:

```command
pappaya check example.pap
```

A program that passes the check is met with silence: nothing is printed, and the command exits with status:

```status
0
```

The exit status is the number a command gives back when it ends. Status 0 means all went well. In a shell such as bash or zsh, `echo $?` prints the status of the command before it.

Pappaya reads English by fixed rules, with no AI. Each sentence must take one of the shapes Pappaya knows and have exactly one meaning, and every name the program uses must have been made where it is used. The check makes sure of this without running the program.

Here is what the four sentences say, from the top:

- `Start the total at 0.` makes a name, `the total`, and gives it the value 0. A name made with `Start` can be changed later.
- `For each number from 1 to 10:` repeats the steps under it for each whole number from 1 to 10, both ends included. Each time round, `the number` is that turn's number. A sentence that ends with a colon owns the numbered steps under it.
- `1. Add the number to the total.` is the one step it owns. It runs ten times, adding each number in turn to the total.
- `Say the total.` writes the total and then a line end to standard output, which is the terminal unless you send it elsewhere. It has no number, so it is not part of the loop: it runs once, after the loop ends.

## Running the program

`pappaya run` checks the program and then runs it:

```pap
Start the total at 0.
For each number from 1 to 10:
1. Add the number to the total.
Say the total.
```

It is run with:

```command
pappaya run example.pap
```

It prints the sum of the numbers from 1 to 10:

```stdout
55
```

It exits with status:

```status
0
```

## Building the program

`pappaya run` runs the program inside Pappaya. `pappaya build` checks it and then turns it into a native executable, a program of its own for your machine. This is the step that needs the pinned `rustc`.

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

The build prints nothing. It leaves one new file in the folder, the executable, named `example` after the program's file. Run it from that folder with `./example`. It prints:

```stdout
55
```

It exits with status:

```status
0
```

## When the checker refuses a program

Change `the total` in the third line to `the totl`, a name that no earlier sentence makes:

```pap
Start the total at 0.
For each number from 1 to 10:
1. Add the number to the totl.
Say the total.
```

Check it with:

```command
pappaya check example.pap
```

It writes to standard error:

```stderr
G0005 (E4) at example.pap, sentence 3 (example.pap:3:1): 1. Add the number to the totl.
  nothing named `the totl` exists here: a name is made in an earlier sentence; did you mean `the total`?
  = fix: Add the number to the total.

```

It exits with status:

```status
3
```

Status 3 means the checker refused the program. The first line of the refusal says what is wrong and where:

- `G0005` is the refusal's code. `E4` is the rule it comes from: rule E4, on names, in the exact English specification, `spec/english-v0.md`.
- `sentence 3` is the third sentence of the program.
- `example.pap:3:1` is the file, then the line and the column where that sentence starts: line 3, column 1.
- After the colon comes the sentence itself, with its step number.

The indented line says that no earlier sentence made a name `the totl`. The `= fix:` line suggests `the total`. Keep the step number `1.` and replace only the sentence after it.

While the typo remains, `pappaya run` and `pappaya build` report the same refusal and exit with status 3. Neither command runs your program. The earlier executable stays in place.

Put `the total` back. The program checks and runs again. To build it again, copy the repaired `example.pap` into a new empty folder first. The default build protects the existing `example` from being overwritten.
