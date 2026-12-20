# Maths with Int and Float

This chapter shows the maths that works today. More is planned: see [Coming later](coming-later.md).

## Whole numbers

`+`, `-`, `*`, `/` and `%` work on two `Int` values. `*`, `/` and `%` go before `+` and `-`, and round brackets change the order.

```papx
function main() -> List[Int] {
    return [2 * 3 + 4, 2 * (3 + 4), 7 / 2, -7 / 2, 7 % 3, -7 % 3];
}
```

It prints:

```stdout
[10, 14, 3, -3, 1, -1]
```

It exits with status:

```status
0
```

Division of whole numbers drops the fraction: it rounds toward zero, so `-7 / 2` is -3, not -4. `%` gives the remainder, and the remainder has the sign of the number divided.

These built-in functions help with whole numbers:

```papx
function main() -> List[Int] {
    return [min(3, 8), max(3, 8), abs(-5), clamp(12, 0, 10), clamp(5, 10, 0)];
}
```

It prints:

```stdout
[3, 8, 5, 10, 10]
```

It exits with status:

```status
0
```

`clamp(x, lo, hi)` keeps a number between two limits, `lo` and `hi`, when `lo` is not above `hi`. It gives `max(lo, min(x, hi))`, so with the limits the wrong way round, as in the last call, the answer is always `lo`.

## When a number is too big

An `Int` holds whole numbers from -9223372036854775808 to 9223372036854775807. A sum that does not fit stops the program, instead of quietly wrapping round to a wrong answer.

```papx
function main() -> Int {
    let largest = 9223372036854775807;
    return largest + 1;
}
```

It writes to standard error:

```stderr
example.papx:3:12: R0001 (R1) Int overflow in 9223372036854775807 + 1
  |
3 |     return largest + 1;
  |            ^^^^^^^^^^^

```

It exits with status:

```status
2
```

When a sum might not fit, use `checked_add`, `checked_sub` or `checked_mul`. Each gives back `Some(result)`, or `None` when the result would not fit.

```papx
function main(out: Stdout) {
    let largest = 9223372036854775807;
    match checked_add(largest, 1) {
        Some(sum) => { print(out, to_string(sum)); }
        None => { print(out, "That sum is too big for an Int."); }
    }
}
```

It prints:

```stdout
That sum is too big for an Int.
```

It exits with status:

```status
0
```

`checked_sub` and `checked_mul` work the same way for taking away and multiplying.

```papx
function main() -> List[Option[Int]] {
    return [checked_sub(-2, 9223372036854775807), checked_mul(4000000000, 4000000000), checked_mul(3, 4)];
}
```

It prints:

```stdout
[None, None, Some(12)]
```

It exits with status:

```status
0
```

`abs` drops a number's sign, as `abs(-5)` showed above. The smallest `Int`, -9223372036854775808, has no positive partner that fits, so `abs` of it stops the program.

```papx
function main() -> Int {
    return abs(-9223372036854775807 - 1);
}
```

It writes to standard error:

```stderr
example.papx:2:12: R0001 (R1) abs of the smallest Int overflows
  |
2 |     return abs(-9223372036854775807 - 1);
  |            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

```

It exits with status:

```status
2
```

Dividing a whole number by zero also stops the program.

```papx
function main() -> Int {
    let shares = 0;
    return 12 / shares;
}
```

It writes to standard error:

```stderr
example.papx:3:12: R0003 (R15) division by zero
  |
3 |     return 12 / shares;
  |            ^^^^^^^^^^^

```

It exits with status:

```status
2
```

## Numbers with a fraction

`Float` numbers are the standard 64-bit floating-point numbers that most languages use (IEEE 754). They never stop the program. Dividing a number other than zero by zero gives infinity, and `0.0 / 0.0` gives `NaN`, "not a number".

```papx
function main() -> List[Float] {
    return [0.1 + 0.2, 1.0 / 3.0, 2.5 * 4.0, 1.0 / 0.0, 0.0 / 0.0];
}
```

It prints:

```stdout
[0.30000000000000004, 0.3333333333333333, 10.0, inf, NaN]
```

It exits with status:

```status
0
```

`0.1 + 0.2` is not exactly `0.3`, because a `Float` stores a fraction in binary. That is true in every language that uses these numbers.

`Int` and `Float` never mix.

```papx
function main() -> Float {
    return 1 + 2.5;
}
```

It writes to standard error:

```stderr
example.papx:2:12: E0100 (R1) `+` needs two Ints, two Floats or two Strings, found Int and Float
  |
2 |     return 1 + 2.5;
  |            ^^^^^^^

```

It exits with status:

```status
3
```

Write `1.0 + 2.5` instead. Today there is no way to turn one into the other, no square root, and no way to turn a `Float` into text, so the only way to show one is to give it back from `main`, as above.

## In English

```papx
function main(out_0: Stdout) {
    print(out_0, to_string(-7 / 2));
}
```

It prints:

```stdout
-3
```

It exits with status:

```status
0
```

Draft English, from the spec case `e7-division`:

```pap e7-division
Say -7 divided by 2 (the remainder is dropped).
```

```papx
function main(out_0: Stdout) {
    print(out_0, to_string(17 % 5));
}
```

It prints:

```stdout
2
```

It exits with status:

```status
0
```

Draft English, from the spec case `e7-remainder`:

```pap e7-remainder
Say the remainder of 17 divided by 5.
```
