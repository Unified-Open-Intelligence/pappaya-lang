# Loops

A loop runs the same statement, or the same steps, once for each turn it takes: once for each number it counts, once for each item of a list, or for as long as a condition is true. A loop can take many turns, one turn or none. In this chapter you count with `For each` from one number to another, and see that both ends are counted and that the say-back says so. You meet a counting that runs nothing, go through a list of words to count them, and repeat steps with `While` for as long as a condition is true.

You need the same tools as in chapter 1: the `pappaya` command to check and run a program, and the pinned `rustc` to build one.

## Counting from 1 to 3

Make a new, empty folder, and save this program in it as `example.pap`:

```pap
For each n from 1 to 3, say n.
```

Run it with:

```command
pappaya run example.pap
```

It prints:

```stdout
1
2
3
```

It exits with status:

```status
0
```

`For each n from 1 to 3, say n.` is a counting. It runs the statement after the comma, `say n`, once for each whole number from 1 to 3, in order. The name after `For each`, here `n`, is the counter: each time round, it is that turn's number. The counting includes both ends, so 1 is the first number said and 3 is the last.

The counter exists only inside its loop. The say-back writes it without `the`, and this chapter does too; `say the n` would mean the same as `say n`.

A counting can own one statement after a comma, as here, or numbered steps after a colon, as chapter 1's `For each number from 1 to 10:` did. An if in chapter 4 had the same two shapes.

## Hearing the counting said back

Save the same program again in a new folder:

```pap
For each n from 1 to 3, say n.
```

Ask Pappaya to say it back:

```command
pappaya explain example.pap
```

It prints:

```stdout
For each n from 1 to 3 (both ends included and worked out once), say n.
```

It exits with status:

```status
0
```

The say-back writes a note after the ends of the counting, as chapter 4's say-back writes a boundary note after `more than`, `less than`, `at least` and `at most`. `both ends included` says that 1 and 3 are both counted. `worked out once` says that each end is worked out a single time, before the first turn. The note is yours to write or to leave out, and the program means the same either way. A note you write must fit the counting's ends as you wrote them, as the section on a counting that runs nothing shows; the checker refuses any other note, such as a comparison's note like `(3 is included)`.

## The ends are worked out once

This program changes the name its end is worked out from, while it counts:

```pap
Start the last at 3.
For each n from 1 to the last, add 1 to the last.
Say the last.
```

Run it with `pappaya run example.pap`. It prints:

```stdout
6
```

It exits with status:

```status
0
```

When the counting starts, `the last` is 3, so the counting runs from 1 to 3. Each turn adds 1 to the last, but the counting worked out its end once, before the first turn, and does not read the last again. It runs three times, and after it the last is 6.

## A counting that runs nothing

A counting counts up, by 1 each turn. When the first end is more than the second, there is no number to count, and its statement never runs:

```pap
For each n from 3 to 1, say "never".
Say "done".
```

Run it with `pappaya run example.pap`. It prints only the line of the sentence after the counting:

```stdout
done
```

It exits with status:

```status
0
```

Nothing runs from 3 to 1: the counting does not count down. The program goes on with the next sentence, `Say "done".`, which writes `done`.

The say-back gives this counting a different note. Save the program again in a new folder:

```pap
For each n from 3 to 1, say "never".
Say "done".
```

Ask Pappaya to say it back:

```command
pappaya explain example.pap
```

It prints:

```stdout
For each n from 3 to 1 (nothing runs because 3 is more than 1), say "never".
Say "done".
```

It exits with status:

```status
0
```

For this program the say-back writes the note `(nothing runs because 3 is more than 1)`. A counting's note takes one of two shapes, where A is the first end and B the second:

- `(nothing runs because A is more than B)`, when A and B are both whole numbers written out and A is more than B;
- `(both ends included and worked out once)`, for every other counting. That includes a counting with a name for an end, such as `the last` above, even when the first end turns out to be more than the second as the program runs.

A note you write names the ends as the counting writes them. `For each n from three to one (nothing runs because three is more than one), say n.` is accepted, and its say-back writes the ends and the note in digits: `For each n from 3 to 1 (nothing runs because 3 is more than 1), say n.` The checker refuses a note that does not fit its counting, such as `(both ends included and worked out once)` after `from 3 to 1`, or `(nothing runs because 3 is more than 1)` after `from three to one`.

## Going through a list

`For each` can also go through a list, one item at a time. This program counts the words in a list of four words:

```pap
Let the words be a list of "red", "green", "blue" and "gold".
Start the count at 0.
For each word in the words:
1. Add 1 to the count.
Say the count.
```

Run it with `pappaya run example.pap`. It prints:

```stdout
4
```

It exits with status:

```status
0
```

Here is what the sentences say, from the top:

- `Let the words be a list of "red", "green", "blue" and "gold".` makes a name, `words`, whose value is a list of four texts. As in chapter 4, the program writes it `the words`. The items of a list are written after `a list of`. The last two items are joined by `and`, and a comma separates each earlier item from the next, so a list of two texts is written `a list of "red" and "gold"`. A comma before the `and` is refused.
- `Start the count at 0.` makes a name, `count`, that will change.
- `For each word in the words:` runs the steps it owns once for each item of the list, in order. The name after `For each`, here `word`, is the item: each time round, it is that turn's item, `"red"`, then `"green"`, then `"blue"`, then `"gold"`. Like a counter, it exists only inside its loop.
- `1. Add 1 to the count.` runs once for each item, so the count goes up by 1 for each word. The step does not use `word`: it only counts.
- `Say the count.` has no number, so it runs once, after the loop, and says how many words the list holds.

## Repeating while a condition is true

A counting takes one turn for each number from its first end to its last, and `For each` over a list one turn for each item. `While` repeats instead for as long as a condition is true:

```pap
Start the count at 1.
While the count is at most 3 (3 is included):
1. Say the count.
2. Add 1 to the count.
```

Run it with `pappaya run example.pap`. It prints:

```stdout
1
2
3
```

It exits with status:

```status
0
```

`While the count is at most 3 (3 is included):` works out its condition before each turn. When the condition is true, the steps it owns run, and then the condition is worked out again. When it is false, the loop ends, and the program goes on after it. The condition is written as an if's condition is in chapter 4, with the same comparisons and the same boundary notes.

Here the count starts at 1. Each turn says the count and then adds 1 to it, so after the third turn the count is 4. `the count is at most 3` is then false, and the loop ends, having written three lines.

In this program it is step 2, `2. Add 1 to the count.`, that makes the condition false in the end. Without that step the count would stay 1, the condition would stay true, and the steps would repeat without end.

A While whose condition is false the first time it is worked out takes no turn: with the count started at 5 instead of 1, this program would write nothing.

Like a counting, a While can own one statement after a comma instead of numbered steps.
