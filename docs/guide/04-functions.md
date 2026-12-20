# Functions

## Giving back a value

A function has a name, its parameters with their types, and, after `->`, the type of value it gives back.

```papx
function area(width: Int, height: Int) -> Int {
    return width * height;
}

function main(out: Stdout) {
    print(out, "Area: " + to_string(area(3, 4)));
}
```

It prints:

```stdout
Area: 12
```

It exits with status:

```status
0
```

`return` gives the value back and ends the function at once. A function that names a result type, other than `Unit`, must return a value on every path. If one path can reach the end without `return`, the checker refuses it.

```papx
function sign(n: Int) -> String {
    if n < 0 {
        return "negative";
    } else if n > 0 {
        return "positive";
    }
}

function main(out: Stdout) {
    print(out, sign(0));
}
```

It writes to standard error:

```stderr
example.papx:1:10: E0119 (R9) `sign` may reach its end without returning a String
  |
1 | function sign(n: Int) -> String {
  |          ^^^^

```

It exits with status:

```status
3
```

When `n` is 0, neither test is true, and `sign` has nothing to give back. A last `return "zero";` fixes it.

Every parameter has its type written out. Inside a function, the types of names are worked out, as in [Values and names](01-values-and-names.md).

## Doing something

A function without `->` gives back nothing. To write, it needs the output handed to it by its caller.

```papx
function greet(out: Stdout, name: String) {
    print(out, "Hello, " + name + ".");
}

function main(out: Stdout) {
    greet(out, "Ada");
    greet(out, "Grace");
}
```

It prints:

```stdout
Hello, Ada.
Hello, Grace.
```

It exits with status:

```status
0
```

## Values are copies

A function cannot change a plain parameter. It works on a copy of the value, so the caller's value is always safe. Handles, such as `out`, are the one exception: passing a handle shares it.

To let a function change the caller's variable, mark the parameter `inout`. The caller marks the argument `inout` too, so the change is visible where the call is made.

```papx
function add_tip(inout bill: Int, percent: Int) {
    bill = bill + bill * percent / 100;
}

function main(out: Stdout) {
    var bill = 80;
    add_tip(inout bill, 15);
    print(out, "With the tip: " + to_string(bill));
}
```

It prints:

```stdout
With the tip: 92
```

It exits with status:

```status
0
```

A third mode, `sink`, hands a value over for good: after the call, the caller may not use that variable until it gives it a new value. Rule R5 in the specification has the details.

Here `main` uses `items` after giving it away:

```papx
function pack(sink items: List[String]) -> Int {
    push(inout items, "map");
    return len(items);
}

function main(out: Stdout) {
    var items = ["tent", "stove"];
    print(out, to_string(pack(sink items)));
    print(out, to_string(len(items)));
}
```

It writes to standard error:

```stderr
example.papx:9:30: E0203 (R5) `items` was given away with `sink`; assign it a new value before using it again
  |
9 |     print(out, to_string(len(items)));
  |                              ^^^^^

```

It exits with status:

```status
3
```

Giving `items` a new value first makes it usable again:

```papx
function pack(sink items: List[String]) -> Int {
    push(inout items, "map");
    return len(items);
}

function main(out: Stdout) {
    var items = ["tent", "stove"];
    print(out, to_string(pack(sink items)));
    items = ["rope"];
    print(out, to_string(len(items)));
}
```

It prints:

```stdout
3
1
```

It exits with status:

```status
0
```

## In English

In the draft English, a procedure starts with "To", and it maps to a function.

```papx
function total(prices: List[Int]) -> Int {
    var sum = 0;
    for p in prices {
        sum = sum + p;
    }
    return sum;
}

function main(out_0: Stdout) {
    let xs = [1, 2, 3];
    print(out_0, to_string(total(xs)));
}
```

It prints:

```stdout
6
```

It exits with status:

```status
0
```

Draft English, from the spec case `e9-procedure-giving`:

```pap e9-procedure-giving
To total using prices (list of numbers), giving number:
1. Start the sum at 0.
2. For each p in the prices, add p to the sum.
3. Give back the sum.
Let the xs be a list of 1, 2 and 3.
Say the result of total using the xs.
```
