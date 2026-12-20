# Values and names

## The first program

A program is a file of definitions. The one that runs is `function main`.

```papx
function main(out: Stdout) {
    print(out, "Hello, world.");
}
```

It prints:

```stdout
Hello, world.
```

It exits with status:

```status
0
```

`main` asks for what it needs from outside the program. Here it asks for `out`, of type `Stdout`: the program's standard output, where its answer goes. Standard output is the terminal, unless the answer is sent to a file or to another program. A function can write only when it is handed something to write to. There is no hidden screen that every function can reach.

`print(out, text)` writes the text and then a line end.

## Values

Every value has a type. These are the basic ones:

- `Int` is a whole number, from about minus nine quintillion to nine quintillion.
- `Float` is a number with a fraction, such as `2.5`.
- `Bool` is `true` or `false`.
- `String` is text, written in double quotes.
- `Unit` has one value, written `()`. It means "nothing to give back".

## Names

`let` gives a value a name. The name keeps that value for good. `var` makes a name whose value may change.

```papx
function main(out: Stdout) {
    let shop = "Corner Bakery";
    let loaves = 12;
    var sold = 3;
    sold = sold + 2;
    print(out, shop + " baked " + to_string(loaves) + " loaves.");
    print(out, to_string(loaves - sold) + " are left.");
}
```

It prints:

```stdout
Corner Bakery baked 12 loaves.
7 are left.
```

It exits with status:

```status
0
```

`+` adds two numbers, and it joins two pieces of text. It never mixes them: a number is not text. `to_string(loaves)` turns the number 12 into the text `"12"` first.

Usually you do not write the type of a name. Pappaya works it out from the value: `loaves` is an `Int` because `12` is. You may write it when it helps the reader: `let loaves: Int = 12;`. When the value gives nothing to learn from, such as an empty list, you must write it: [Lists](07-lists.md) shows this.

## When a name cannot change

A name made with `let` cannot be given a new value. The checker refuses the program before it runs.

```papx
function main(out: Stdout) {
    let sold = 3;
    sold = 5;
    print(out, to_string(sold));
}
```

It writes to standard error:

```stderr
example.papx:3:5: E0200 (R4) `sold` is declared with `let` and cannot change; declare it with `var`
  |
3 |     sold = 5;
  |     ^^^^
  = fix: declare `sold` with `var`

```

It exits with status:

```status
3
```

Read the message from the left. `example.papx:3:5` is the file, the line and the column. `E0200` is the code of the problem, and `R4` is the rule in the specification that explains it. The last line offers a fix. Status 3 means the program never ran.

## Constants

A name that starts with a capital letter, made with `let` outside any function, is a constant. Its value is written out directly, such as `8` or `"Bakery"`, never worked out from other values. Every function can read it.

```papx
let MAX_GUESTS = 8;

function main(out: Stdout) {
    print(out, "A table seats " + to_string(MAX_GUESTS) + ".");
}
```

It prints:

```stdout
A table seats 8.
```

It exits with status:

```status
0
```

Outside a function, a program may define only functions, records, choices and constants. There is no variable outside a function, so no value can change behind a function's back.

## The same program in English

Here is a short program the English draft gives words for. The handle is named `out_0` because that is the name the English mapping makes.

```papx
function main(out_0: Stdout) {
    var x = 1;
    x = 5;
    print(out_0, to_string(x));
}
```

It prints:

```stdout
5
```

It exits with status:

```status
0
```

Draft English, from the spec case `e8-start-set`:

```pap e8-start-set
Start the x at 1.
Set the x to 5.
Say the x.
```

"Start" makes a `var`, and "Let" makes a `let`. "Say" is `print` to standard output.
