# Errors and Result

Some things can fail: text that should hold a number may not, a file may be missing. In Pappaya a failure is a value, and the type says so.

## Option: a value that may be missing

`Option[T]` is either `Some(value)` or `None`. `parse_int(text)` gives back an `Option[Int]`, because not every text holds a number.

```papx
function main(out: Stdout) {
    for text in ["42", "forty"] {
        match parse_int(text) {
            Some(number) => { print(out, text + " is the number " + to_string(number) + "."); }
            None => { print(out, text + " is not a number."); }
        }
    }
}
```

It prints:

```stdout
42 is the number 42.
forty is not a number.
```

It exits with status:

```status
0
```

There is no `null`. A value that may be missing always has a type that says so, and `match` makes you handle both cases.

## Result: success or a reason for failure

`Result[T, E]` is either `Ok(value)` or `Err(reason)`. Use it when the caller should know why something failed.

```papx
function parse_age(text: String) -> Result[Int, String] {
    match parse_int(text) {
        Some(age) => {
            if age < 0 {
                return Err("an age cannot be negative");
            }
            return Ok(age);
        }
        None => { return Err(text + " is not a whole number"); }
    }
}

function main(out: Stdout) {
    for text in ["42", "-3", "forty"] {
        match parse_age(text) {
            Ok(age) => { print(out, "age " + to_string(age)); }
            Err(reason) => { print(out, "refused: " + reason); }
        }
    }
}
```

It prints:

```stdout
age 42
refused: an age cannot be negative
refused: forty is not a whole number
```

It exits with status:

```status
0
```

## Passing a failure on with ?

Often a function cannot do anything useful with a failure except pass it to its own caller. The `?` after a `Result` does that. On `Ok(value)` it gives the value. On `Err(reason)` it returns that `Err` from the function at once.

```papx
function parse_age(text: String) -> Result[Int, String] {
    match parse_int(text) {
        Some(age) => {
            if age < 0 or age > 150 {
                return Err("an age must be from 0 to 150");
            }
            return Ok(age);
        }
        None => { return Err(text + " is not a whole number"); }
    }
}

function total_age(first: String, second: String) -> Result[Int, String] {
    let a = parse_age(first)?;
    let b = parse_age(second)?;
    return Ok(a + b);
}

function main() -> List[Result[Int, String]] {
    return [total_age("30", "41"), total_age("30", "forty"), total_age("-3", "1")];
}
```

It prints:

```stdout
[Ok(71), Err("forty is not a whole number"), Err("an age must be from 0 to 150")]
```

It exits with status:

```status
0
```

Each age is at most 150, so the sum `a + b` always fits in an `Int`.

`?` works only inside a function that itself returns a `Result` with the same error type. Elsewhere the checker refuses it.

```papx
function parse_age(text: String) -> Result[Int, String] {
    match parse_int(text) {
        Some(age) => { return Ok(age); }
        None => { return Err(text + " is not a whole number"); }
    }
}

function main(out: Stdout) {
    let age = parse_age("forty")?;
    print(out, to_string(age));
}
```

It writes to standard error:

```stderr
example.papx:9:15: E0204 (R10) `?` can only be used in a function that returns a Result, and this one returns Unit
  |
9 |     let age = parse_age("forty")?;
  |               ^^^^^^^^^^^^^^^^^^^

```

It exits with status:

```status
3
```

Here `main` returns nothing, so there is no caller to pass the failure to. Use `match`, or make `main` return a `Result`.

When `main` gives back `Err(reason)`, Pappaya writes `error:` and the reason to standard error and exits with status 1.

```papx
function main() -> Result[Int, String] {
    return Err("no bookings today");
}
```

It writes to standard error:

```stderr
error: no bookings today
```

It exits with status:

```status
1
```

When `main` gives back `Ok(value)`, it prints the value.

```papx
function main() -> Result[Int, String] {
    return Ok(72);
}
```

It prints:

```stdout
72
```

It exits with status:

```status
0
```

`Ok(())` prints nothing, because `()` is no value at all.

```papx
function main() -> Result[Unit, String] {
    return Ok(());
}
```

It exits with status:

```status
0
```

## Never drop a Result

The checker does not make you use a `Result`. A call on a line of its own throws its `Result` away, failure and all, without a word.

```papx
function main(out: Stdout, fs: Fs) {
    write_file(fs, "", "hello");
    print(out, "carried on");
}
```

It prints:

```stdout
carried on
```

It exits with status:

```status
0
```

An empty path names no file, so the write failed and no file was made, but nothing said so. Always use `?` or `match` on a `Result`.

## Errors and stops

A `Result` is for failures you expect, such as bad input. A mistake in the program itself, such as reading past the end of a list or dividing a whole number by zero, is not a `Result`. It stops the program with status 2 and a code that starts with `R`, such as `R0002`. [Maths with Int and Float](09-maths.md) shows how to check a sum before it can go wrong.

## In English

```papx
function check_age(age: Int) -> Result[Int, String] {
    if age < 0 { return Err("negative"); }
    return Ok(age);
}
function main(out_0: Stdout) {
    match check_age(-1) {
        Ok(years) => { print(out_0, to_string(years)); }
        Err(why) => { print(out_0, why); }
    }
}
```

It prints:

```stdout
negative
```

It exits with status:

```status
0
```

Draft English, from the spec case `e9-giving-a-result`:

```pap e9-giving-a-result
To check age using age (number), giving number or failure of text:
1. If the age is less than 0 (0 is not included), give back failure with "negative".
2. Give back the age.
Depending on the outcome of check age using -1:
1. If it is success with years, say years.
2. If it is failure with why, say why.
```
