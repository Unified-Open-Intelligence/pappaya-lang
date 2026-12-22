# Input and output

A program has three streams. It reads from **standard input**, writes its answers to **standard output** and can send separate messages to **standard error**. A terminal often shows both output streams together. You can keep them separate when you save a report.

Save each program as `example.pap` in a new, empty folder.

## Asking for one line

Ask for a name and greet the person. Put a short record of what happened on standard error.

```pap
Ask "Name?" and call the answer the name.
Say "Hello, " followed by the name.
Say "greeted" on standard error.
```

Use this command.

```command
pappaya run example.pap
```

Wait for the question. Type `Bo` and press Enter. The labels in this trace show which lines the program prints (`out`), which you type (`in`) and which go to standard error (`err`). Leave the labels out when typing.

```trace
out Name?
in Bo
out Hello, Bo
err greeted
```

The exit status is

```status
0
```

`Ask` finishes the question with a line end before waiting for an answer. The answer is `Bo`, without the line end. The greeting goes to the same stream as the question. The trace checks the lines in order on each stream. It makes no promise about which of the two last lines you see first when the streams are shown together.

## When there is no line to read

Start the same program again. This time end the input before typing anything. In a macOS or Linux terminal, press Control-D at the start of the empty line. Pressing Enter would supply an empty line instead.

```pap
Ask "Name?" and call the answer the name.
Say "Hello, " followed by the name.
Say "greeted" on standard error.
```

It prints

```stdout
Name?
```

It writes this to standard error.

```stderr
error: IoError.Failed("standard input")
```

The exit status is

```status
1
```

There was no answer, so neither the greeting nor the last message was written.

## Reading more than one line

`Read the rest` takes everything up to the end of the input, keeping the line ends it finds. Run this program with the same command.

```pap
Read the rest of the input and call it the message.
Say "From Bo: " without a line end.
Say the message without a line end.
```

Give it these two lines, ending the input just after `Friday`. The `no-newline` label means there is no line end after the last word.

```stdin no-newline
See you
Friday
```

It prints the prefix and message together, with no extra line end.

```stdout no-newline
From Bo: See you
Friday
```

The exit status is

```status
0
```

The first `Say` leaves the line open for the start of the message. The one line break you see came from the input. The second `Say` leaves the end of the message exactly as it was.
