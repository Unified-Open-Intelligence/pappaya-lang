# Lists

A list keeps its items in order. You can visit them all, read one by its position, or start a copy and change just that copy. Let's use the same three prices each time.

Save each program as `example.pap` in a new, empty folder.

## Adding the prices

Start at zero and add one price on each turn.

```pap
Start the sum at 0.
Let the prices be a list of 3, 5 and 7.
For each p in the prices, add p to the sum.
Say the sum.
```

Use this command.

```command
pappaya run example.pap
```

It prints

```stdout
15
```

The exit status is

```status
0
```

The sum goes from 0 to 3, then to 8 and finally to 15. You never need to give a position when you visit every item with `For each`.

## Which price is at position 1?

Run this shorter program with the same command.

```pap
Let the prices be a list of 3, 5 and 7.
Say the item at position 1 in the prices.
```

It prints

```stdout
5
```

The exit status is

```status
0
```

The first price is at position **0**. Position 1 is the second price and position 2 is the third.

Ask Pappaya to read the same program back.

```pap
Let the prices be a list of 3, 5 and 7.
Say the item at position 1 in the prices.
```

Use this command.

```command
pappaya explain example.pap
```

It prints

```stdout
Let the prices be a list of 3, 5 and 7.
Say the item at position 1 in the prices (counting from 0).
```

The exit status is

```status
0
```

The note `(counting from 0)` makes the starting position visible. You can write the note yourself. Leaving it out never changes which item you get.

## Trying a new first price

What would happen if the first price went up to 9? Use `pappaya run example.pap` to try it on a copy.

```pap
Let the prices be a list of 3, 5 and 7.
Start the copy at the prices.
Set the item at position 0 in the copy to 9.
Say the item at position 0 in the prices.
Say the item at position 0 in the copy.
```

It prints

```stdout
3
9
```

The exit status is

```status
0
```

The first line shows the original price. The second shows the changed price. You can keep both lists and use either one later.

## Going past the end

A list of three items has no position 3. Run this program to see where it stops.

```pap
Let the prices be a list of 3, 5 and 7.
Say the item at position 3 in the prices.
```

It writes this to standard error.

```stderr
R0002 (R15) at example.pap, sentence 2 (example.pap:2:1): Say the item at position 3 in the prices.
  there is no item at position 3: the list has 3 items

```

The exit status is

```status
2
```

This program passes the checker. It stops when it tries to read the missing item. The message quotes the sentence and points to line 2. Change 3 to 2 there to read the last price, 7.
