# Errors

If a file is missing, you can give the reader a helpful message and continue, or you can let the failure reach the caller. Other problems, like dividing by zero, stop the program where they happen.

Save each example as `example.pap` in a new, empty folder. Leave `scores.txt` missing throughout.

## Handling a failure here

The procedure promises text on success. Its read can also fail. Ask for **the outcome of** the call to see which happened.

```pap
To load, giving text:
1. Read the file "scores.txt" and call it the scores.
2. Give back the scores.
Depending on the outcome of load:
1. If it is success with t, say t.
2. If it is failure with anything, say "no scores available".
```

Use this command.

```command
pappaya run example.pap
```

It prints

```stdout
no scores available
```

The exit status is

```status
0
```

`Depending on` gives each outcome its own step. Here `anything` means we use the same message for every failure. The program has dealt with it and can finish normally.

## Passing the failure on

Keep the procedure and ask for **the result of** the call. Add `(stopping on failure)` to say what to do if there is no result. Run with the same command.

```pap
To load, giving text:
1. Read the file "scores.txt" and call it the scores.
2. Give back the scores.
Say the result of load (stopping on failure).
```

It writes this to standard error.

```stderr
error: IoError.NotFound("scores.txt")
```

The exit status is

```status
1
```

On success `Say` would print the text. Here the failure reaches the top of the program, and the command reports the missing file. Compare the two programs with `pappaya explain example.pap`. It reads each back exactly as shown, including the different words at the call.

## Leaving the choice unstated

Try this version with `pappaya check example.pap`, `pappaya run example.pap` and `pappaya build example.pap`. A refusal stops all three commands before a program runs or a binary is written.

```pap
To load, giving text:
1. Read the file "scores.txt" and call it the scores.
2. Give back the scores.
Say the result of load.
```

All three commands give the same message on standard error.

```stderr
G0009 (E5) at example.pap, sentence 4 (example.pap:4:1): Say the result of load.
  this procedure can fail, and the result of it does not say what happens when it does
  = fix: Say the result of load (stopping on failure).

```

The exit status is

```status
3
```

The suggested fix passes the failure on. If you want to keep going, use the first program's `Depending on` instead.

## Dropping a failure

A procedure can also give back a failure of its own. Here it refuses the number 9. Try calling it as a step on its own.

```pap
To check using n (number), giving number or failure of text:
1. If the n is 9, give back failure with "nine".
2. Give back the n.
Check using 9.
Say "done".
```

All three commands give the same message on standard error.

```stderr
G0009 (E5) at example.pap, sentence 4 (example.pap:4:1): Check using 9.
  this call would drop the procedure's failure unseen

```

The exit status is

```status
3
```

Without a rule for the failure the program might say `done` after a failed check. The checker points to the call.

## When a run stops at a sentence

An **abort** stops the run at the offending sentence. Run this program with `pappaya run example.pap`. The note says what whole-number division does with a remainder.

```pap
Say 10 divided by 0 (the remainder is dropped).
```

It writes this to standard error.

```stderr
R0003 (R15) at example.pap, sentence 1 (example.pap:1:1): Say 10 divided by 0 (the remainder is dropped).
  division by zero

```

The exit status is

```status
2
```

The note tells you how to read the division. Zero is still an invalid divisor. The error names line 1 and quotes the sentence, so you know where to check the divisor before dividing.

## When a refusal comes first

Remove the note. Try the same three commands as for a missing failure note.

```pap
Say 10 divided by 0.
```

All three commands give the same message on standard error.

```stderr
G0009 (E5) at example.pap, sentence 1 (example.pap:1:1): Say 10 divided by 0.
  dividing whole numbers drops the remainder, and nothing in this sentence says so
  = fix: Say 10 divided by 0 (the remainder is dropped).

```

The exit status is

```status
3
```

Here the checker needs the rule for the remainder spelled out. The program never gets as far as dividing. The exit status tells you which stage to look at. A normal finish gives 0, a failure passed all the way out gives 1, an abort during a run gives 2 and a refusal before the run gives 3.
