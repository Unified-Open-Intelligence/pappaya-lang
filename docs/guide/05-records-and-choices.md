# Records and choices

Pappaya has two ways to make a type of your own. A **record** (`struct`) holds several named values together. A **choice** (`enum`) is one of a fixed set of options.

## Records

```papx
struct Booking {
    name: String,
    guests: Int,
}

function main(out: Stdout) {
    var booking = Booking { name: "Rivera", guests: 4 };
    booking.guests = booking.guests + 1;
    print(out, booking.name + ", table for " + to_string(booking.guests) + ".");
}
```

It prints:

```stdout
Rivera, table for 5.
```

It exits with status:

```status
0
```

A record value names every field, in any order: `Booking { guests: 4, name: "Rivera" }` is the same value. A dot reads a field, and on a `var` a dot can also change one. Leaving a field out, or adding one the record does not have, is refused.

```papx
struct Booking {
    name: String,
    guests: Int,
}

function main() -> Booking {
    return Booking { name: "Rivera" };
}
```

It writes to standard error:

```stderr
example.papx:7:12: E0110 (R1) `Booking` is missing field(s) `guests`
  |
7 |     return Booking { name: "Rivera" };
  |            ^^^^^^^^^^^^^^^^^^^^^^^^^^

```

It exits with status:

```status
3
```

A field the record does not have is refused too.

```papx
struct Booking {
    name: String,
    guests: Int,
}

function main() -> Booking {
    return Booking { name: "Rivera", guests: 4, notes: "window" };
}
```

It writes to standard error:

```stderr
example.papx:7:49: E0110 (R1) record `Booking` has no field `notes`
  |
7 |     return Booking { name: "Rivera", guests: 4, notes: "window" };
  |                                                 ^^^^^

```

It exits with status:

```status
3
```

## Seeing a whole value

When `main` gives back a record, Pappaya prints it in a fixed form when the program ends. This is the easiest way to see a record whole. The same rule (R19) covers every value `main` gives back, in four cases: `()` and `Ok(())` print nothing; any other `Ok(v)` prints `v`; `Err(e)` writes `error: ` and `e` to standard error and exits with status 1; and any other value, such as this `Point`, prints itself. [Errors and Result](08-errors-and-result.md) shows `Ok(())`, `Ok(v)` and `Err(e)`.

```papx
struct Point {
    x: Int,
    y: Int,
}

function main() -> Point {
    return Point { x: 3, y: -1 };
}
```

It prints:

```stdout
Point { x: 3, y: -1 }
```

It exits with status:

```status
0
```

## Choices

A choice lists its options. An option may carry values, written in round brackets after its name.

```papx
enum Size {
    Small,
    Medium,
    Large,
}

enum Reply {
    Spoken(String),
    Silent,
}

function main() -> List[Reply] {
    let size = Size.Medium;
    if size == Size.Medium {
        return [Reply.Spoken("A medium, coming up."), Reply.Silent];
    }
    return [];
}
```

It prints:

```stdout
[Reply.Spoken("A medium, coming up."), Reply.Silent]
```

It exits with status:

```status
0
```

An option is written with its choice's name in front: `Size.Medium`, `Reply.Silent`. An option with no values has no round brackets. To look inside an option and use what it carries, use `match`, the next chapter.

## In English

```papx
struct Patient { name: String, age: Int }
function main(out_0: Stdout) {
    var p = Patient { name: "Ann", age: 4 };
    p.age = p.age + 1;
    print(out_0, p.name + " is " + to_string(p.age));
}
```

It prints:

```stdout
Ann is 5
```

It exits with status:

```status
0
```

Draft English, from the spec case `e7-record`:

```pap e7-record
Each patient has: name (text) and age (number).
Start the p at a new patient with name "Ann" and age 4.
Add 1 to the age of the p.
Say the name of the p followed by " is " followed by the age of the p as text.
```
