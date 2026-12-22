# Functions

You can give a set of steps a name and use it wherever you need those steps. This is a **procedure**. A procedure can give back a value, like the total of two prices. It can also do a job, like announcing the next person in a queue.

Use a new, empty folder for each example. Save the program as `example.pap`. You can read either working program back with `pappaya explain example.pap`. Both are written as Pappaya says them back.

## Giving back a number

What is the total of 2 and 3? Teach Pappaya how to total two numbers, then ask it to say the answer.

```pap
To total using left (number) and right (number), giving number:
1. Give back the left plus the right.
Say the result of total using 2 and 3.
```

Use this command.

```command
pappaya run example.pap
```

It prints

```stdout
5
```

The exit status is

```status
0
```

The first line names the procedure `total`. The two names after `using` are its **parameters**. Each takes one number. The words `giving number` promise a number back. The numbered steps belong to the procedure. Here there is just one, which works out the sum and gives it back.

The last line calls the procedure. The arguments go in order, so `left` gets 2 and `right` gets 3. The words `the result of` let you use the answer where you would use any other number. Only the last line prints it.

## Doing a job

Run this program with the same command.

```pap
To announce using name (text):
1. Say "Next: " followed by the name.
Announce using "Bo".
```

It prints

```stdout
Next: Bo
```

The exit status is

```status
0
```

Here the step inside `announce` does the printing. The heading ends after the parameter. There is no value to give back, so the call is a sentence on its own.

## Leaving out an argument

Try each of the next two programs with `pappaya check example.pap`, `pappaya run example.pap` and `pappaya build example.pap`. Each command checks the call before any step runs. Neither program leaves a binary.

Here the call gives `left` a value. What should `right` be?

```pap
To total using left (number) and right (number), giving number:
1. Give back the left plus the right.
Say the result of total using 2.
```

All three commands give the same message on standard error.

```stderr
G0003 (E5) at example.pap, sentence 3 (example.pap:3:1): Say the result of total using 2.
  `the result of total using 2` does not read as one value

```

The exit status is

```status
3
```

Read the heading again. It asks for two numbers. Put `and 3` back before the full stop to complete the call.

## Passing the wrong kind of value

This time both arguments are present, but the quotes around `"3"` make it text.

```pap
To total using left (number) and right (number), giving number:
1. Give back the left plus the right.
Say the result of total using 2 and "3".
```

All three commands give the same message on standard error.

```stderr
E15 at example.pap, sentence 3 (example.pap:3:1): Say the result of total using 2 and "3".
  this place needs a number, but the value here is text

```

The exit status is

```status
3
```

Remove the quotes to pass a number. If you use `pappaya check --json example.pap`, the report gives the underlying code `E0100` and rule `R1` for this mismatch.
