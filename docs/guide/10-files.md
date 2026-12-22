# Files

A short file name like `scores.txt` is relative to the folder **where you run the program**. A binary can live in another folder. Moving into a new folder before running it changes where it looks for the scores.

A program that uses a file sentence gets a **file-system handle**. Pappaya supplies it behind the scenes, so you will see no handle in `pappaya explain example.pap`. In this edition the handle reaches every file the user running the program may reach. The planned rules for effects will narrow that access. There is no sandbox here. Read a program before running it.

Use a new, empty folder for each example and save the program as `example.pap`. A write can replace an existing file.

## Keeping a note

Write a short message, read the file and say what came back.

```pap
Write "hello" to the file "note.txt".
Read the file "note.txt" and call it the note.
Say the note.
```

Use this command.

```command
pappaya run example.pap
```

It prints

```stdout
hello
```

The file `note.txt` now holds exactly five letters. The write added no line end.

```file-after note.txt no-newline
hello
```

The exit status is

```status
0
```

## How many scores are there?

Use one score per line. This little report splits the text at each line break, written as `"\n"`, and counts the pieces.

```pap
Read the file "scores.txt" and call it the scores.
Let the rows be the result of split using the scores and "\n".
Say the number of items in the rows.
```

Before running the program, create `scores.txt` in the folder where you will run it. End the file immediately after the 8.

```file scores.txt no-newline
4
6
8
```

It prints

```stdout
3
```

The exit status is

```status
0
```

Here two line breaks separate three scores. This counts pieces of text, so it relies on the file's format. A final line break would add an empty piece.

## What if the file is missing?

Run the same report in a fresh folder, this time without creating `scores.txt`.

```pap
Read the file "scores.txt" and call it the scores.
Let the rows be the result of split using the scores and "\n".
Say the number of items in the rows.
```

It writes this to standard error.

```stderr
error: IoError.NotFound("scores.txt")
```

The exit status is

```status
1
```

The read passed the failure on. The program never reached the count. Even if you build the binary beside a copy of `scores.txt`, starting it from a folder without that file gives this same result.

## Choosing a message for a missing file

You can inspect the outcome of a read yourself. Run this in another folder with no scores file.

```pap
Depending on the contents of the file "scores.txt":
1. If it is success with text, say text.
2. If it is failure with problem:
2.1. Depending on problem:
2.1.1. If it is missing with path, say "missing: " followed by path.
2.1.2. Otherwise, say "cannot read scores".
```

It prints

```stdout
missing: scores.txt
```

The exit status is

```status
0
```

On success you get the text. On failure you get a problem. The second `Depending on` checks which problem it is. A missing file gives you the path. The last step covers other problems, such as being unable to read the file.

## Which failure can the procedure pass on?

Here the heading promises that any failure will be text. Try `pappaya check example.pap`, `pappaya run example.pap` and `pappaya build example.pap`.

```pap
To load, giving text or failure of text:
1. Read the file "scores.txt" and call it the scores.
2. Give back the scores.
```

All three commands give the same message on standard error.

```stderr
E15 at example.pap, sentence 2 (example.pap:2:1): 1. Read the file "scores.txt" and call it the scores.
  this can fail with an io error, but its procedure fails only with text

```

The exit status is

```status
3
```

A read can pass on an input or output error, with information such as the missing path. That breaks the promise on the first line. The report from `pappaya check --json example.pap` identifies `E0204` under rule `R10` at the read step. The next chapter shows how to let the caller deal with that failure.
