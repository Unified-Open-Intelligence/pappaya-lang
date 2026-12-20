# Loops

Pappaya has two loops. `while` repeats as long as a condition is true. `for` takes each item of a list in turn.

## while

```papx
function main(out: Stdout) {
    var countdown = 3;
    while countdown > 0 {
        print(out, to_string(countdown));
        countdown = countdown - 1;
    }
    print(out, "Lift off.");
}
```

It prints:

```stdout
3
2
1
Lift off.
```

It exits with status:

```status
0
```

The condition is checked before each pass. When it is false, the loop ends and the program goes on below it. A loop repeats only while its condition stays true and each pass through its body finishes normally: a `return` leaves the loop and the function, and an error that stops the program stops the loop with it. If the condition never becomes false and every pass finishes normally, the loop never ends.

This loop's condition is always true, but its first pass divides by zero, and that stops the program:

```papx
function main() {
    while true {
        let x = 1 / 0;
    }
}
```

It writes to standard error:

```stderr
example.papx:3:17: R0003 (R15) division by zero
  |
3 |         let x = 1 / 0;
  |                 ^^^^^

```

It exits with status:

```status
2
```

## for

```papx
function main(out: Stdout) {
    let prices = [3, 5, 7];
    var total = 0;
    for price in prices {
        total = total + price;
    }
    print(out, "Total: " + to_string(total));
}
```

It prints:

```stdout
Total: 15
```

It exits with status:

```status
0
```

`[3, 5, 7]` is a list of three numbers; [Lists](07-lists.md) shows more. `for` reads the list once, at the start, and gives each item a name in turn. Here the name is `price`. The name cannot be changed inside the loop.

## Stopping early

There is no `break` and no `continue`. To stop a loop early, put the reason to stop in its condition.

```papx
function main(out: Stdout) {
    let readings = [4, 9, 12, 3, 15];
    var position = 0;
    while position < len(readings) and readings[position] <= 10 {
        position = position + 1;
    }
    if position < len(readings) {
        print(out, "The first reading over 10 is at position " + to_string(position) + ".");
    }
}
```

It prints:

```stdout
The first reading over 10 is at position 2.
```

It exits with status:

```status
0
```

`len(readings)` is the number of items in the list, and `readings[position]` is the item at a position. Positions count from 0, so the third reading is at position 2. The loop stops at the first reading over 10, or at the end of the list. `and` looks at its right side only when the left side is true, so `readings[position]` is never read past the end. Inside a function, `return` also ends a loop at once: see [Classic algorithms](10-algorithms.md).

## In English

```papx
function main(out_0: Stdout) {
    var x = 1;
    while x < 100 {
        x = x * 2;
    }
    print(out_0, to_string(x));
}
```

It prints:

```stdout
128
```

It exits with status:

```status
0
```

Draft English, from the spec case `e8-while`:

```pap e8-while
Start the x at 1.
While the x is less than 100 (100 is not included), set the x to the x times 2.
Say the x.
```

```papx
function main(out_0: Stdout) {
    var sum = 0;
    let prices = [3, 5, 7];
    for p in prices {
        sum = sum + p;
    }
    print(out_0, to_string(sum));
}
```

It prints:

```stdout
15
```

It exits with status:

```status
0
```

Draft English, from the spec case `e8-for-each`:

```pap e8-for-each
Start the sum at 0.
Let the prices be a list of 3, 5 and 7.
For each p in the prices, add p to the sum.
Say the sum.
```

English can also count from one number to another. Strict Pappaya has no counting loop of its own, so the English maps to a `while` loop with names it makes up for itself. The loop runs while a flag, `going_1`, is true. Each time round it compares the counter with the end: when they are equal it clears the flag instead of adding one, so the counter is never pushed past the end.

```papx
function main(out_0: Stdout) {
    var next_1 = 1;
    let last_1 = 3;
    var going_1 = next_1 <= last_1;
    while going_1 {
        let n = next_1;
        print(out_0, to_string(n));
        if next_1 == last_1 { going_1 = false; } else { next_1 = next_1 + 1; }
    }
}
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

Draft English, from the spec case `e8-counting`:

```pap e8-counting
For each n from 1 to 3 (both ends included and worked out once), say n.
```
