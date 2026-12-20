# Lists

A list holds any number of values of one type, in order. Its type is written `List[Int]`, `List[String]`, and so on.

## Making and changing a list

```papx
function main(out: Stdout) {
    var names = ["Ada", "Grace"];
    push(inout names, "Alan");
    print(out, to_string(len(names)) + " names");
    print(out, "The first is " + names[0] + ".");
    names[1] = "Hopper";
    print(out, join(names, ", "));
}
```

It prints:

```stdout
3 names
The first is Ada.
Ada, Hopper, Alan
```

It exits with status:

```status
0
```

- `push(inout names, "Alan")` adds an item at the end. The list changes, so it is marked `inout`.
- `len(names)` is the number of items.
- `names[0]` is the item at position 0. Positions count from 0.
- `names[1] = "Hopper"` replaces an item.
- `join(names, ", ")` makes one text from a list of texts.

A name given an empty list needs its type written, because nothing tells the checker what the list will hold.

```papx
function main() -> Int {
    var found = [];
    return len(found);
}
```

It writes to standard error:

```stderr
example.papx:2:17: E0112 (R3) cannot infer the full type of this value; write the type, as in `let x: List[Int] = ...;`
  |
2 |     var found = [];
  |                 ^^

```

It exits with status:

```status
3
```

Written as `var found: List[Int] = [];`, the program checks.

## A position that is not there

Reading a position past the end stops the program.

```papx
function main() -> Int {
    let scores = [7, 9];
    return scores[2];
}
```

It writes to standard error:

```stderr
example.papx:3:19: R0002 (R15) index 2 is outside a List of 2 item(s)
  |
3 |     return scores[2];
  |                   ^

```

It exits with status:

```status
2
```

When you do not know that a position exists, use `get(list, position)`. It gives back `Some(item)`, or `None` when there is no such item. [Errors and Result](08-errors-and-result.md) explains `Some` and `None`.

```papx
function main(out: Stdout) {
    let scores = [7, 9];
    match get(scores, 2) {
        Some(score) => { print(out, "The third score is " + to_string(score) + "."); }
        None => { print(out, "There is no third score."); }
    }
}
```

It prints:

```stdout
There is no third score.
```

It exits with status:

```status
0
```

## Lists are values

Giving a list a second name makes a copy. Changing one copy does not change the other.

```papx
function main(out: Stdout) {
    let first = [1, 2, 3];
    var second = first;
    push(inout second, 4);
    print(out, to_string(len(first)) + " and " + to_string(len(second)));
}
```

It prints:

```stdout
3 and 4
```

It exits with status:

```status
0
```

## Lists from text

`split_words(text)` splits a text at runs of whitespace and drops empty words. `split(text, separator)` splits it at a separator you choose. `chars(text)` gives each character on its own.

```papx
function main() -> List[List[String]] {
    return [split_words("  tea  and   toast "), split("a,b,,c", ","), chars("pap")];
}
```

It prints:

```stdout
[["tea", "and", "toast"], ["a", "b", "", "c"], ["p", "a", "p"]]
```

It exits with status:

```status
0
```

The spec defines whitespace as four characters: spaces, tabs, carriage returns and line ends. The program below uses only those.

```papx
function main() -> List[List[String]] {
    return [split_words("tea\tand\nmilk"), split_words("  two   spaces  ")];
}
```

It prints:

```stdout
[["tea", "and", "milk"], ["two", "spaces"]]
```

It exits with status:

```status
0
```

## In English

```papx
function main(out_0: Stdout) {
    var xs = [1];
    push(inout xs, 5);
    print(out_0, to_string(len(xs)));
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

Draft English, from the spec case `e8-add-to-list`:

```pap e8-add-to-list
Start the xs at a list of 1.
Add 5 to the xs.
Say the number of items in the xs.
```

```papx
function main(out_0: Stdout) {
    var xs = [4, 5, 6];
    xs[0] = 9;
    print(out_0, to_string(xs[0]));
}
```

It prints:

```stdout
9
```

It exits with status:

```status
0
```

Draft English, from the spec case `e7-position`:

```pap e7-position
Start the xs at a list of 4, 5 and 6.
Set the item at position 0 in the xs (counting from 0) to 9.
Say the item at position 0 in the xs (counting from 0).
```
