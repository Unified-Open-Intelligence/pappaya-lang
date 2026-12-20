---
name: pappaya
description: Write, check, explain, repair, run or build Pappaya programs. Use for .pap files, Pappaya exact English, compiler refusals, fix hints and native builds with pappaya.
---

# Writing Pappaya

This skill is licensed under MIT-0. The separate `llms.txt` reference is licensed under Apache-2.0.

Write exact English in one UTF-8 `.pap` file or in a folder of `.pap` files with `main.pap` as the entry point. The other files supply definitions. Blank lines are ignored. Every other line must be a heading, a numbered step or part of a sentence. There are no comments. The `pappaya` command checks each sentence by fixed rules, reads the program back, runs it and builds a native executable without AI.

Read the accompanying `llms.txt` before writing. It includes the exact English specification, guide chapters, command help and examples of English refusals. Look up the forms you need there.

## How to work

Before writing, record what should happen for a small example. Check both sides of each boundary and the boundary itself. Include empty input where it matters. Keep every requested output, error, exit status and file change. Never delete or soften a sentence to make a check pass. Never hard-code an example answer, ask for extra input or files, or hide a failure with `Work out the outcome of` to get a pass. Never use `--allow-other-rustc`. A `= fix:` suggestion can change the meaning. If you cannot clear a refusal, report the sentence, the refusal and the unmet requirement.

1. Write the program. Use the requested file name in every command below. If none was given, use `program.pap`. For a folder program, replace `program.pap` with the folder path.
2. Check it with `pappaya check program.pap`. A program that passes prints nothing and exits with status 0.
3. A refused program exits with status 3. Read standard error for the code, rule and location of each refusal. It may point to a sentence or a chapter heading. Look for `= try:` forms, `= reading:` alternatives and a possible `= fix:`. Compare each reading with the request. If the intended meaning is unclear, say what needs clarification. Reporting stops after 50 refusals.
4. Repair the reported sentences or headings and check again. A missing definition can hide errors in sentences that depend on it.
5. In a check-only environment, stop as soon as the check passes. Keep the accepted file unchanged under the requested name. Keep every source file in a folder program. Skip `explain`, `run` and `build`. Report which commands were unavailable.

Read the reason if a command fails. For example, status 64 with a message that only checks are allowed means the tool blocked the command. Do not change the program to fix a tool restriction or claim that a blocked command passed.

When you can explain, run and build after a successful check, follow these steps.

1. Read `pappaya explain program.pap`, which says the program back in exact English. Compare its inputs, outputs, errors and file changes with the request before executing anything. If they differ, repair the program and check again. Stop if a path could reach outside the test folder.
2. Use a fresh folder for each run, with copies of the same input files. Copy the checked source into the first folder. For a folder program, keep all its participating `.pap` files together in their own subfolder. Run `pappaya run program.pap` with any arguments after the source path.
3. Copy the same source file or subfolder into a separate empty folder. Choose an unused name for the binary, distinct from the source, inputs and outputs. Use that name for `NAME` in `pappaya build program.pap -o NAME`. Copy the binary into the second run folder and run it with the same arguments and standard input.
4. Compare each run's output, error messages, exit status and file changes with what you expected.

## Where to look in llms.txt

The reference has 117323 bytes. Search for these chapter headings in order.

- **Pappaya specification, v0: the exact English chapter**
- **A first program**
- **Building a binary you can hand to someone else**
- **Values and names**
- **If and otherwise**
- **Loops**
- **The `pappaya` command**
- **One refused program for each refusal code**

## How to read the blocks

Every code block here and in `llms.txt` has one of these labels:

- `pap run`: a whole program that the check accepts, with what its run is given and what it gives. `pappaya run` and the built program both give exactly that. When the block names a `check` or `explain` command, it shows what that command prints instead, and `pappaya run` and the built program give the same as each other.
- `pap refused`: a whole program that the check refuses, with exactly what `pappaya check` prints on it, or the command the block names.
- `pap fragment`: text shown and never run: a sentence, part of a program, or strict code that the specification quotes.

A `pap run` or `pap refused` block is made of parts, each opened by a line `-- NAME --`. The first part is the program, under its file name. Then come, in order and only when there is something to give: `command`, the `pappaya` command the block shows, when it is not the plain run or check; `args`, one argument on each line; `stdin`, the standard input; `file NAME`, a file in the folder before the run; then `stdout`, `stderr`, `file-after NAME` for a file the run makes or changes, and `status`, the exit status. A part missing from a block is empty: no arguments, no input, nothing written. A part's text is its lines, each ending with a line end; ` no-newline` after a part's name means its text has no line end at the end.

## Before your first check

| If you wrote this | What to try | Tested example |
|---|---|---|
| Two values after `Say` | Join texts with `followed by`. Convert the number with `as text`. | [One value](#say-takes-one-value) |
| A failure at the top level | Declare that the program can give back a failure. | [Error status](#ending-with-an-error-line-and-status-1) |
| `failure with "a" followed by B` | Put brackets around the joined text. | [Joined message](#ending-with-an-error-line-and-status-1) |
| `the arguments` inside a procedure | Loop over the arguments in the main program and pass each name to the procedure. | [Arguments](#where-the-arguments-may-be-used) |
| One item per line after splitting | Skip only the empty item after the final line end. | [Last item](#splitting-a-files-text-on-line-ends) |
| `If it is success` | Write `success with anything` when you discard the value. | [Success](#a-file-that-cannot-be-read) |
| `failure with missing with anything` | Name the error and inspect it in a second `Depending on`. | [Missing file](#a-file-that-cannot-be-read) |
| A new step number for `Otherwise` after `If` | Repeat the number of the matching `If`. | [Step numbers](#numbering-an-otherwise) |
| `the least price` | Replace the limit word `least` with `lowest`. | [Names](#words-a-name-may-not-hold) |
| A numbered line copied over with a fix | Keep the step number and replace only its sentence. | [Applying a fix](#repairing-a-numbered-step) |

## Mistakes a first program makes

### Repairing a numbered step

The checker cannot read these two values as one. First repair the form.

```pap refused
-- program.pap --
For each number from 1 to 2:
1. Say "Box " number.
-- stderr --
G0003 (E5) at program.pap, sentence 2 (program.pap:2:1): 1. Say "Box " number.
  `"Box " number` is not a value this place takes

-- status --
3
```

The checker can now read the sentence. It reports G0009 because `followed by` needs text on both sides and the right side is a number (E5).

```pap refused
-- program.pap --
For each number from 1 to 2:
1. Say "Box " followed by number.
-- stderr --
G0009 (E5) at program.pap, sentence 2 (program.pap:2:1): 1. Say "Box " followed by number.
  followed by joins two texts, but here one side is a number
  = fix: Say "Box " followed by number as text.

-- status --
3
```

The hint starts with `Say`. Keep `1. ` in the file, including the space. Check again and compare the output with the request.

```pap run
-- program.pap --
For each number from 1 to 2:
1. Say "Box " followed by number as text.
-- stdout --
Box 1
Box 2
-- status --
0
```

### Say takes one value

By default, `Say` writes one value, a text or a whole number, and a line end. Two values side by side are refused:

```pap refused
-- program.pap --
Let the cups be 3.
Say "Cups of flour: " the cups.
-- stderr --
G0003 (E5) at program.pap, sentence 2 (program.pap:2:1): Say "Cups of flour: " the cups.
  `"Cups of flour: " the cups` is not a value this place takes

-- status --
3
```

`followed by` joins two texts into one, but only texts:

```pap refused
-- program.pap --
Let the cups be 3.
Say "Cups of flour: " followed by the cups.
-- stderr --
G0009 (E5) at program.pap, sentence 2 (program.pap:2:1): Say "Cups of flour: " followed by the cups.
  followed by joins two texts, but here one side is a number
  = fix: Say "Cups of flour: " followed by the cups as text.

-- status --
3
```

`as text` turns a number into text. A number alone may be said as it is:

```pap run
-- program.pap --
Let the cups be 3.
Say "Cups of flour: " followed by (the cups as text).
Say the cups times 2.
-- stdout --
Cups of flour: 3
6
-- status --
0
```

### Ending with an error line and status 1

To report a text failure at the top level in this example, declare `The program gives back nothing or failure of text.` Without that declaration the checker refuses the example’s `Give back`. An ordinary file read can stop the program with its own error message, as [A file that cannot be read](#a-file-that-cannot-be-read) shows.

```pap refused
-- program.pap --
If the number of items in the arguments is not 1, give back failure with "usage: greet NAME".
Say "Hello, " followed by the item at position 0 in the arguments.
-- stderr --
G0007 (E3) at program.pap, sentence 1 (program.pap:1:1): If the number of items in the arguments is not 1, give back failure with "usage: greet NAME".
  Give back belongs only in a procedure that gives a kind, or in a program that gives back a kind, and this one gives back nothing

-- status --
3
```

A failure with a joined text needs brackets around the joined text, since `failure with "a" followed by B` reads as a failure followed by more text:

```pap refused
-- program.pap --
The program gives back nothing or failure of text.
Let the name be "-x".
If the name starts with "-", give back failure with "not a name: " followed by the name.
-- stderr --
G0009 (E5) at program.pap, sentence 3 (program.pap:3:1): If the name starts with "-", give back failure with "not a name: " followed by the name.
  followed by joins two texts, but here one side is an outcome that can fail

-- status --
3
```

A failure that reaches the end of the program writes `error: `, the failure and a line end to standard error, and the program exits with status 1:

```pap run
-- program.pap --
The program gives back nothing or failure of text.
If the number of items in the arguments is not 1, give back failure with "usage: greet NAME".
Let the name be the item at position 0 in the arguments.
If the name starts with "-", give back failure with ("not a name: " followed by the name).
Say "Hello, " followed by the name.
-- stderr --
error: usage: greet NAME
-- status --
1
```

The same program, given one argument:

```pap run
-- program.pap --
The program gives back nothing or failure of text.
If the number of items in the arguments is not 1, give back failure with "usage: greet NAME".
Let the name be the item at position 0 in the arguments.
If the name starts with "-", give back failure with ("not a name: " followed by the name).
Say "Hello, " followed by the name.
-- args --
Ada
-- stdout --
Hello, Ada
-- status --
0
```

A name starting with a dash takes the other failure path. The message includes the name.

```pap run
-- program.pap --
The program gives back nothing or failure of text.
If the number of items in the arguments is not 1, give back failure with "usage: greet NAME".
Let the name be the item at position 0 in the arguments.
If the name starts with "-", give back failure with ("not a name: " followed by the name).
Say "Hello, " followed by the name.
-- args --
-x
-- stderr --
error: not a name: -x
-- status --
1
```

### Where the arguments may be used

`the arguments`, the list of texts given after the program's file name, may be used only in the program's own statements, not inside a procedure:

```pap refused
-- program.pap --
To greet:
1. For each name in the arguments, say "Hello, " followed by name.
Greet.
-- stderr --
G0007 (E3) at program.pap, sentence 2 (program.pap:2:1): 1. For each name in the arguments, say "Hello, " followed by name.
  the arguments can be used only in the program's own statements

-- status --
3
```

Give a procedure what it needs from the arguments as a parameter:

```pap run
-- program.pap --
To greet using who (text):
1. Say "Hello, " followed by the who.
For each name in the arguments, greet using name.
-- args --
Ada
Bo
-- stdout --
Hello, Ada
Hello, Bo
-- status --
0
```

### Splitting a file's text on line ends

This example uses LF line endings. Splitting on `"\n"` gives one last empty item when the text ends with LF. For a file with CRLF line endings, splitting on LF alone leaves the carriage return in each item before a line end.

```pap run
-- program.pap --
Read the file "guests.txt" and call it the text.
For each guest in the result of split using the text and "\n", say "Welcome, " followed by guest followed by "!".
-- file guests.txt --
Ada
Bo
-- stdout --
Welcome, Ada!
Welcome, Bo!
Welcome, !
-- status --
0
```

Leave out the last item when it is empty. An empty file splits into one empty item, so it then has no lines:

```pap run
-- program.pap --
Read the file "guests.txt" and call it the text.
Let the guests be the result of split using the text and "\n".
Start the count at the number of items in the guests.
If the item at position (the count minus 1) in the guests is "", set the count to the count minus 1.
For each place from 0 to the count minus 1, say "Welcome, " followed by the item at position place in the guests.
-- file guests.txt --
Ada
Bo
-- stdout --
Welcome, Ada
Welcome, Bo
-- status --
0
```

### A file that cannot be read

`Read the file` stops the program when the file cannot be read, and the error line then names the failure in strict code:

```pap run
-- program.pap --
Read the file "guests.txt" and call it the text.
Say "The guest list is ready.".
-- stderr --
error: IoError.NotFound("guests.txt")
-- status --
1
```

To choose the message, take the file's contents as an outcome with `Depending on`. A case names its value: `success with anything` or `success with NAME`, never `success` alone:

```pap refused
-- program.pap --
Depending on the contents of the file "guests.txt":
1. If it is success:
1.1. Say "The guest list is ready.".
2. If it is failure with anything, say "cannot read guests.txt".
-- stderr --
G0003 (E5) at program.pap, sentence 2 (program.pap:2:1): 1. If it is success:
  `success` is not a case exact English reads: a case is one number, text, true or false or option, no value, some N, success with N, failure with N or anything, and a range or any other condition is tested with if, not with a depending on

-- status --
3
```

With a readable file, the success case runs and discards the contents.

```pap run
-- program.pap --
Depending on the contents of the file "guests.txt":
1. If it is success with anything:
1.1. Say "The guest list is ready.".
2. If it is failure with anything, say "cannot read guests.txt".
-- file guests.txt --
Ada
-- stdout --
The guest list is ready.
-- status --
0
```

A failure case cannot also name the kind of io error inside it:

```pap refused
-- program.pap --
The program gives back nothing or failure of text.
Depending on the contents of the file "guests.txt":
1. If it is success with anything, say "The guest list is ready.".
2. If it is failure with missing with anything, give back failure with "there is no guests.txt".
3. If it is failure with anything, give back failure with "cannot read guests.txt".
-- stderr --
G0003 (E5) at program.pap, sentence 4 (program.pap:4:1): 2. If it is failure with missing with anything, give back failure with "there is no guests.txt".
  `failure with missing with anything` is not a case exact English reads: a case is one number, text, true or false or option, no value, some N, success with N, failure with N or anything, and a range or any other condition is tested with if, not with a depending on

-- status --
3
```

Name the failure, then look inside it with a second `Depending on`. The io errors are `missing`, `denied`, `binary` and `failed`, each with the path:

```pap run
-- program.pap --
The program gives back nothing or failure of text.
Depending on the contents of the file "guests.txt":
1. If it is success with anything, say "The guest list is ready.".
2. If it is failure with problem:
2.1. Depending on problem:
2.1.1. If it is missing with anything, give back failure with "there is no guests.txt".
2.1.2. Otherwise, give back failure with "cannot read guests.txt".
-- stderr --
error: there is no guests.txt
-- status --
1
```

### Numbering an Otherwise

The cases of a `Depending on` are numbered one after another, as above. An `Otherwise` after an `If` is not: it repeats the number of the `If` it belongs to:

```pap refused
-- program.pap --
For each number from 1 to 3:
1. If number is 2, say "two".
2. Otherwise, say "not two".
-- stderr --
G0007 (E3) at program.pap, sentence 3 (program.pap:3:1): 2. Otherwise, say "not two".
  an Otherwise repeats the number of the If it belongs to, and that number is 1.

-- status --
3
```

```pap run
-- program.pap --
For each number from 1 to 3:
1. If number is 2, say "two".
1. Otherwise, say "not two".
-- stdout --
not two
two
not two
-- status --
0
```

### Words a name may not hold

An unquoted name cannot contain a reserved word, a number word or a limit word. This applies to loop items, counters and parameters too. The limit words are more, less, fewer, over, under, least, most, up, exactly, once and twice. When using a local, constant or parameter written in words, put `the` before it, as in `the lowest price` or `the who`. Omit `the` for a loop item or counter, a name bound in a case, or a parameter in a procedure heading. For example, `To greet using who (text):` introduces `who`, and the steps use `the who`. See E4 for quoted names.

```pap refused
-- program.pap --
Let the least price be 3.
Say the least price.
-- stderr --
G0004 (E4) at program.pap, sentence 1 (program.pap:1:1): Let the least price be 3.
  `the least price` uses `least`, a limit word: exact English keeps it for limits, so a name in words cannot hold it

-- status --
3
```

```pap run
-- program.pap --
Let the lowest price be 3.
Say the lowest price.
-- stdout --
3
-- status --
0
```

The reserved words are listed under rule E4 in `llms.txt`.
