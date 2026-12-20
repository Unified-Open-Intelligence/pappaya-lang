# Match

`match` looks at a value and runs the case that fits it. Each case is a pattern, `=>`, and a block.

## Matching a choice

```papx
enum Drink {
    Tea,
    Coffee(Int),
    Water,
}

function price(drink: Drink) -> Int {
    match drink {
        Drink.Tea => { return 2; }
        Drink.Coffee(shots) => { return 2 + shots; }
        Drink.Water => { return 0; }
    }
}

function main(out: Stdout) {
    let order = [Drink.Tea, Drink.Coffee(2), Drink.Water];
    var total = 0;
    for drink in order {
        total = total + price(drink);
    }
    print(out, "Total: " + to_string(total));
}
```

It prints:

```stdout
Total: 6
```

It exits with status:

```status
0
```

`Drink.Coffee(shots)` fits any coffee, and gives the name `shots` to the number it carries. Since every case returns, `price` returns on every path.

## Every case is covered

A `match` must cover every option. If one is missing, the checker says so before the program runs.

```papx
enum Drink {
    Tea,
    Coffee(Int),
    Water,
}

function main(out: Stdout) {
    let drink = Drink.Water;
    match drink {
        Drink.Tea => { print(out, "tea"); }
        Drink.Coffee(shots) => { print(out, "coffee"); }
    }
}
```

It writes to standard error:

```stderr
example.papx:9:5: E0105 (R7) this match does not cover `Drink.Water`; add the missing case(s) or a `_` case
  |
9 |     match drink {
  |     ^^^^^^^^^^^^^

```

It exits with status:

```status
3
```

When a new option is added to a choice, every `match` that forgot it is found this way, unless the `match` has a `_` case, which fits the new option too.

## The catch-all

`_` fits anything. A match on a number or a text cannot list every value, so it needs a `_` case.

```papx
function main(out: Stdout) {
    let day = 6;
    match day {
        6 => { print(out, "Saturday"); }
        7 => { print(out, "Sunday"); }
        _ => { print(out, "A weekday"); }
    }
}
```

It prints:

```stdout
Saturday
```

It exits with status:

```status
0
```

Cases are tried in order, and the first that fits runs. So put `_` last: a case after it never runs, and the checker does not warn about it. Here the `6` case can never run.

```papx
function main(out: Stdout) {
    let day = 6;
    match day {
        _ => { print(out, "any day"); }
        6 => { print(out, "Saturday"); }
    }
}
```

It prints:

```stdout
any day
```

It exits with status:

```status
0
```

Patterns are one level deep. `Some(Ok(x))` is refused, because inside `Some( )` only a name or `_` may stand.

```papx
function main() -> Int {
    let found = Some(Ok(3));
    match found {
        Some(Ok(x)) => { return x; }
        _ => { return 0; }
    }
}
```

It writes to standard error:

```stderr
example.papx:4:14: P0001 (S2) a name to bind or `_` must start with a lowercase letter or `_`, found `Ok`
  |
4 |         Some(Ok(x)) => { return x; }
  |              ^^

```

It exits with status:

```status
3
```

Match on the outer value, then match again on what it carries.

## In English

```papx
enum Reply { Spoken(String), Silent }
function main(out_0: Stdout) {
    let r = Reply.Spoken("hi");
    match r {
        Reply.Spoken(words) => { print(out_0, words); }
        Reply.Silent => { print(out_0, "..."); }
    }
}
```

It prints:

```stdout
hi
```

It exits with status:

```status
0
```

Draft English, from the spec case `e7-options-with-values`:

```pap e7-options-with-values
Each reply is one of: spoken (text) or silent.
Let the r be spoken with "hi".
Depending on the r:
1. If it is spoken with words, say words.
2. If it is silent, say "...".
```
