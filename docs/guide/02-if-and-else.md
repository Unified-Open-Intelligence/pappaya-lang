# If and else

## Choosing between two paths

`if` runs a block when its condition is true. `else` runs a block when it is false. `else if` adds another test.

```papx
function main(out: Stdout) {
    let guests = 9;
    if guests > 8 {
        print(out, "Too many for one table.");
    } else if guests == 0 {
        print(out, "No one is coming.");
    } else {
        print(out, "One table is enough.");
    }
}
```

It prints:

```stdout
Too many for one table.
```

It exits with status:

```status
0
```

The tests run from the top, and the first one that is true wins.

## Conditions

A condition must be a `Bool`. A number is not true or false by itself.

```papx
function main(out: Stdout) {
    let guests = 9;
    if guests {
        print(out, "guests");
    }
}
```

It writes to standard error:

```stderr
example.papx:3:8: E0111 (R8) a condition must be a Bool, found Int
  |
3 |     if guests {
  |        ^^^^^^

```

It exits with status:

```status
3
```

Write what you mean instead: `if guests > 0`.

`==` and `!=` compare any two values of the same type: numbers, texts, lists, records and the rest, though not handles such as `out`. The other four compare two `Int` values, two `Float` values or two texts. Texts compare character by character.

| Write | Means |
|---|---|
| `a == b` | a is equal to b |
| `a != b` | a is not equal to b |
| `a < b`, `a <= b` | a is less than b, or at most b |
| `a > b`, `a >= b` | a is more than b, or at least b |

`and` and `or` join two conditions, and `not` turns one condition around. They are words, not symbols.

```papx
let MAX_GUESTS = 8;

function main(out: Stdout) {
    let guests = 4;
    let booked = false;
    if guests >= 1 and guests <= MAX_GUESTS and not booked {
        print(out, "Walk in.");
    }
    if booked or guests > MAX_GUESTS {
        print(out, "Check the book first.");
    }
}
```

It prints:

```stdout
Walk in.
```

It exits with status:

```status
0
```

`and` looks at its right side only when the left side is true. `or` looks at its right side only when the left side is false. So the left side can guard the right one. In the next program the list is empty, so `names[0]` would stop the program, but `or` never reaches it.

```papx
function main() -> Bool {
    let names: List[String] = [];
    return len(names) == 0 or names[0] == "Ann";
}
```

It prints:

```stdout
true
```

It exits with status:

```status
0
```

Comparisons do not chain. To say that `guests` is between 1 and 8, write two comparisons joined by `and`, as above.

```papx
function main(out: Stdout) {
    let guests = 4;
    if 1 <= guests <= 8 {
        print(out, "fits");
    }
}
```

It writes to standard error:

```stderr
example.papx:3:20: P0001 (S2) comparisons do not chain; combine them with `and`
  |
3 |     if 1 <= guests <= 8 {
  |                    ^^

```

It exits with status:

```status
3
```

A code that starts with `P` means the text could not be read as Pappaya at all, so nothing else was checked.

## Making a value with if

`if` is a statement. It does not give back a value. To choose a value, start a `var` and set it in the branches.

```papx
function main(out: Stdout) {
    let score = 72;
    var grade = "fail";
    if score >= 70 {
        grade = "merit";
    } else if score >= 50 {
        grade = "pass";
    }
    print(out, grade);
}
```

It prints:

```stdout
merit
```

It exits with status:

```status
0
```

## In English

```papx
function main(out_0: Stdout) {
    let n = 2;
    if n == 1 { print(out_0, "one"); } else if n == 2 { print(out_0, "two"); } else { print(out_0, "many"); }
}
```

It prints:

```stdout
two
```

It exits with status:

```status
0
```

Draft English, from the spec case `e8-chain`:

```pap e8-chain
Let the n be 2.
If the n is 1, say "one".
Otherwise, if the n is 2, say "two".
Otherwise, say "many".
```

Every comparison in the English has one exact meaning. The next case shows the note that says whether the boundary itself counts.

```papx
function main(out_0: Stdout) {
    let total = 50;
    if total > 50 { print(out_0, "more"); } else { print(out_0, "not more"); }
}
```

It prints:

```stdout
not more
```

It exits with status:

```status
0
```

Draft English, from the spec case `e6-more-than`:

```pap e6-more-than
Let the total be 50.
If the total is more than 50 (50 is not included), say "more".
Otherwise, say "not more".
```
