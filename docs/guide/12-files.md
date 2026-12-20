# Files

To read or write files, `main` asks for the `Fs` handle. A path such as `notes.txt` is found in the folder the program runs in.

## Writing and reading a file

```papx
function main(out: Stdout, fs: Fs) -> Result[Unit, IoError] {
    write_file(fs, "shopping.txt", "bread\nmilk\neggs\n")?;
    let text = read_file(fs, "shopping.txt")?;
    let items = split(trim(text), "\n");
    print(out, to_string(len(items)) + " things to buy, first " + items[0]);
    return Ok(());
}
```

It prints:

```stdout
3 things to buy, first bread
```

Afterwards the file `shopping.txt` holds:

```file-after shopping.txt
bread
milk
eggs
```

It exits with status:

```status
0
```

`write_file(fs, path, text)` creates the file, or replaces what it held. A write that fails part of the way through may leave the file partly written. `read_file(fs, path)` gives back the whole file as text. `\n` inside a text is a line end. `trim` removes the line end after `eggs`, so that `split` does not make an empty last item.

## Working through a file

```papx
function grade(score: Int) -> String {
    if score >= 70 {
        return "merit";
    } else if score >= 50 {
        return "pass";
    }
    return "fail";
}

function main(out: Stdout, err: Stderr, fs: Fs) -> Result[Unit, IoError] {
    let text = read_file(fs, "scores.txt")?;
    for line in split(trim(text), "\n") {
        let parts = split_words(line);
        if len(parts) != 2 {
            print(err, "skipped: " + line);
        } else {
            match parse_int(parts[1]) {
                Some(score) => { print(out, parts[0] + ": " + grade(score)); }
                None => { print(err, "not a score: " + line); }
            }
        }
    }
    return Ok(());
}
```

The file `scores.txt` holds:

```file scores.txt
Ada 91
Grace 64
Alan forty
Edsger 38
Barbara
```

It prints:

```stdout
Ada: merit
Grace: pass
Edsger: fail
```

It writes to standard error:

```stderr
not a score: Alan forty
skipped: Barbara
```

It exits with status:

```status
0
```

## When a file cannot be read

A failed read is an `Err` holding an `IoError`. The `IoError` says what went wrong: `NotFound`, `Denied`, `NotText` for bytes that are not text, or `Failed` for anything else. Each carries the path.

```papx
function main(out: Stdout, fs: Fs) {
    match read_file(fs, "settings.txt") {
        Ok(text) => { print(out, text); }
        Err(problem) => {
            match problem {
                IoError.NotFound(path) => { print(out, "There is no " + path + " yet, so the defaults are used."); }
                _ => { print(out, "The settings cannot be read."); }
            }
        }
    }
}
```

It prints:

```stdout
There is no settings.txt yet, so the defaults are used.
```

It exits with status:

```status
0
```

Reading and writing files never stops the program. Every failure comes back as a value, so the program decides what happens next. Use `?` or `match` on it: a `Result` that is dropped hides the failure, as [Errors and Result](08-errors-and-result.md) shows.

## In English

```papx
function main(out_0: Stdout, fs_0: Fs) -> Result[Unit, IoError] {
    write_file(fs_0, "note.txt", "hello")?;
    let note = read_file(fs_0, "note.txt")?;
    print(out_0, note);
    return Ok(());
}
```

It prints:

```stdout
hello
```

Afterwards the file `note.txt` holds, with no newline at the end:

```file-after note.txt no-newline
hello
```

It exits with status:

```status
0
```

Draft English, from the spec case `e10-files`:

```pap e10-files
Write "hello" to the file "note.txt".
Read the file "note.txt" and call it the note.
Say the note.
```

A failure passed on with `?` all the way out of `main` is written to standard error, and the program exits with status 1.

```papx
function main(out_0: Stdout, fs_0: Fs) -> Result[Unit, IoError] {
    let note = read_file(fs_0, "no such file.txt")?;
    print(out_0, "never");
    return Ok(());
}
```

It writes to standard error:

```stderr
error: IoError.NotFound("no such file.txt")
```

It exits with status:

```status
1
```

Draft English, from the spec case `e10-missing-file`:

```pap e10-missing-file
Read the file "no such file.txt" and call it the note.
Say "never".
```

A whole program, from the spec's worked example, reads a file line by line and grades each line. The file ends with a newline, so splitting it on `"\n"` leaves an empty last line, which the program passes over.

```papx
let PassMark = 50;
function grade(score: Int) -> String {
    if score >= 70 { return "merit"; }
    if score >= PassMark { return "pass"; }
    return "fail";
}
function report(out_0: Stdout, err_0: Stderr, line: String) {
    let parts = split_words(line);
    if len(parts) == 0 { return; }
    if len(parts) != 2 {
        print(err_0, "skipped: " + line);
    } else {
        let name = parts[0];
        match parse_int(parts[1]) {
            Some(score) => { print(out_0, name + ": " + grade(score)); }
            None => { print(err_0, "not a score: " + line); }
        }
    }
}
function main(out_0: Stdout, err_0: Stderr, fs_0: Fs) {
    match read_file(fs_0, "scores.txt") {
        Ok(text) => {
            for line in split(text, "\n") {
                report(out_0, err_0, line);
            }
        }
        Err(_) => { print(err_0, "cannot read scores.txt"); }
    }
}
```

The file `scores.txt` holds:

```file scores.txt
Ann 72
Di 55
Bo 40
Cy x
bad
```

It prints:

```stdout
Ann: merit
Di: pass
Bo: fail
```

It writes to standard error:

```stderr
not a score: Cy x
skipped: bad
```

It exits with status:

```status
0
```

Draft English, from the spec case `e16-worked-program`:

```pap e16-worked-program
# Grades
The pass mark is 50.
To grade using score (number), giving text:
1. If the score is at least 70 (70 is included), give back "merit".
2. If the score is at least the pass mark (the pass mark is included), give back "pass".
3. Give back "fail".
To report using line (text):
1. Let the parts be the result of split words using the line.
2. If the number of items in the parts is 0, stop.
3. If the number of items in the parts is not 2, say "skipped: " followed by the line on standard error.
3. Otherwise:
3.1. Let the name be the item at position 0 in the parts (counting from 0).
3.2. Depending on the number written in (the item at position 1 in the parts (counting from 0)):
3.2.1. If it is some score, say the name followed by ": " followed by the result of grade using score.
3.2.2. If it is no value, say "not a score: " followed by the line on standard error.
# The class
Depending on the contents of the file "scores.txt":
1. If it is success with text:
1.1. For each line in the result of split using text and "\n", report using line.
2. If it is failure with anything, say "cannot read scores.txt" on standard error.
```
