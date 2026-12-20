# If and otherwise

A program often has to choose what to do. In this chapter you write sentences that start with `If`, which do something only when a condition is true, and sentences that start with `Otherwise`, which say what to do when it is false. You compare whole numbers, and see that `more than`, `less than`, `at least` and `at most` each have one exact boundary, and that the say-back always says whether that boundary itself is included. Then you put an if inside an if, find out which if each Otherwise belongs to, and read what the checker says about an Otherwise that belongs to no if.

You need the same tools as in chapter 1: the `pappaya` command to check and run a program, and the pinned `rustc` to build one.

## A pass mark

Make a new, empty folder, and save this program in it as `example.pap`. A score of 50 or more passes:

```pap
Let the score be 49.
If the score is at least 50 (50 is included), say "pass".
Otherwise, say "fail".
```

Run it with:

```command
pappaya run example.pap
```

The score is below 50, so it prints:

```stdout
fail
```

It exits with status:

```status
0
```

Here is what the sentences say, from the top:

- `Let the score be 49.` makes a name, `score`, with the value 49. As in chapter 3, the program writes it `the score`: `the` may come before a name, but it is not part of the name.
- `If the score is at least 50 (50 is included), say "pass".` is an if. Between `If` and the comma come its condition, `the score is at least 50`, which is either true or false when the program runs, and then the condition's note, `(50 is included)`, which the next section explains. The statement after the comma, `say "pass"`, runs only when the condition is true. `Say` with a text in double quotes writes the text, without the quotes, and then a line end.
- `Otherwise, say "fail".` belongs to the if just before it. Its statement runs only when that if's condition is false.

So the program writes exactly one of the two texts: `pass` or `fail`.

## Where the boundary lies

Change 49 to 50, so that the score is exactly the pass mark:

```pap
Let the score be 50.
If the score is at least 50 (50 is included), say "pass".
Otherwise, say "fail".
```

Run it with `pappaya run example.pap`. It prints:

```stdout
pass
```

It exits with status:

```status
0
```

Change it to 51 and run it again:

```pap
Let the score be 51.
If the score is at least 50 (50 is included), say "pass".
Otherwise, say "fail".
```

It prints:

```stdout
pass
```

It exits with status:

```status
0
```

`at least 50` is true for 50 itself and for every number above it, so 49 fails, and 50 and 51 both pass. The note in round brackets, `(50 is included)`, says so in words: the boundary, 50, is on the passing side.

These are the comparisons of whole numbers that this chapter teaches. Each follows `is` in a condition, where N is a whole number, such as 50, or a name that holds one. Each of the first four has one exact boundary, N, and a note that may follow it to say on which side N falls; `N` alone is true only for N itself and takes no note:

| Comparison | True when the left side is | Its note |
|---|---|---|
| `more than N` | above N | `(N is not included)` |
| `less than N` | below N | `(N is not included)` |
| `at least N` | N or above | `(N is included)` |
| `at most N` | N or below | `(N is included)` |
| `N` alone | N | none |

Each comparison has other spellings, such as `over N` for `more than N`; rule E6 of `spec/english-v0.md` lists them all.

## Hearing the boundary said back

The note is yours to write or to leave out, and the program means the same either way. A note you write must match its comparison: its value is written as the comparison writes it, and it says `is included` after `at least` and `at most`, and `is not included` after `more than` and `less than`. The checker refuses any other note, and a note after `N` alone. Here is the pass mark with no note, and with the if and its Otherwise on one line. A sentence can end at a full stop followed by a space, not only at the end of a line, so one line can hold two sentences:

```pap
Let the score be 50.
If the score is at least 50, say "pass". Otherwise, say "fail".
```

Ask Pappaya to say it back:

```command
pappaya explain example.pap
```

It prints:

```stdout
Let the score be 50.
If the score is at least 50 (50 is included), say "pass".
Otherwise, say "fail".
```

It exits with status:

```status
0
```

The say-back always writes the note after the first four comparisons of the table, so whoever reads it can see that a score of exactly 50 passes. It also writes each sentence on a line of its own, so the Otherwise gets a line of its own, under the if it belongs to.

## An if inside an if

An if can own numbered steps instead of one statement after a comma. As with `For each` in chapter 1, it then ends with a colon and its steps follow it. An Otherwise can own steps in the same way. A step can itself be an if that owns steps, and the steps that step `1.` owns are numbered `1.1.`, `1.2.` and so on. This program puts one if inside another:

```pap
Let the x be 2.
If the x is more than 0:
1. If the x is 1:
1.1. Say "one".
1. Otherwise:
1.1. Say "more".
Otherwise, say "none".
```

Run it with `pappaya run example.pap`. It prints:

```stdout
more
```

It exits with status:

```status
0
```

The program has two ifs and two Otherwise sentences. An Otherwise belongs to the last sentence before it at its own level, with the steps that sentence owns between them. That sentence must be in the Otherwise's own chapter, and it must be an if, or a chain of ifs written with `Otherwise, if`, that has no Otherwise yet. If it is anything else, the checker refuses the Otherwise. Here:

- `1. Otherwise:` repeats the number of step `1.`, so it stands at that step's level and belongs to step 1, `1. If the x is 1:`. Its own step, `1.1. Say "more".`, runs when both of these hold: the x is more than 0, so that the outer if runs its steps, and the x is not 1.
- `Otherwise, say "none".` has no number, so it belongs to the last sentence before it that has none, `If the x is more than 0:`. The numbered lines between them are that if's steps. Its statement runs when the x is not more than 0.

`the x is 1` is true when the x is exactly 1. Here the x is 2. It is more than 0, so step 1 runs; it is not 1, so the Otherwise of step 1 runs, and the program says `more`. With an x of 1 it says `one`, and with an x of 0 it says `none`.

## When an Otherwise belongs to no if

A program can be split into chapters by headings. A heading is a line made of `#`, one space and a title, such as `# Results`. It starts a chapter, which runs to the next heading or to the end of the file. The sentences before the first heading are the opening chapter, which has no title. An Otherwise belongs only to an if in its own chapter, so a heading ends an if: an Otherwise after the heading cannot belong to an if in the chapter before it.

This program puts a heading between the pass mark's if and its Otherwise:

```pap
Let the score be 49.
If the score is at least 50 (50 is included):
1. Say "pass".
# Results
Otherwise:
1. Say "fail".
```

Check it with:

```command
pappaya check example.pap
```

It writes to standard error:

```stderr
G0007 (E3) at chapter Results, sentence 1 (example.pap:5:1): Otherwise:
  an Otherwise must follow an if that has no Otherwise yet, in the same chapter at the same step level

```

It exits with status:

```status
3
```

`G0007` is the code for a sentence out of place, and `E3` is the rule it comes from, on numbered steps, in `spec/english-v0.md`. `chapter Results, sentence 1` says where the Otherwise stands: it is the first sentence of the chapter titled `Results`. The refusals in chapters 1 and 3 named the file instead, `at example.pap`, because their sentences were in the opening chapter. `example.pap:5:1` is line 5, column 1, and after the colon comes the sentence itself, `Otherwise:`. The line under it says what an Otherwise needs: an if before it that has no Otherwise yet, in the same chapter and at the same step level.

`pappaya run`, `pappaya explain` and `pappaya build` refuse the program in the same way, with the same lines and status 3. Nothing runs, and `pappaya build` writes no file. Take the heading out, or move it above the if, and the program checks again.
