# Input and output

A program reaches outside itself only through **handles**. `main` asks for the ones it needs, by type, and the system running the program hands them over. There are four:

| Type | What it reaches |
|---|---|
| `Stdin` | standard input |
| `Stdout` | standard output |
| `Stderr` | standard error |
| `Fs` | the file system, in [Files](12-files.md) |

`main` may also ask for a `List[String]`: the arguments given after the file name, each one a text. The parameters may come in any order, and their names are yours to choose. A function that is not `main` gets a handle only when its caller passes one on. So you can tell what a function can reach by reading its parameters.

## Reading lines

`read_line(input)` gives back the next line, without its line end. It gives `Some(line)`, or `None` when the input has run out. Reading can fail, so the answer comes wrapped in a `Result`, and `?` passes a failure on.

```papx
function main(input: Stdin, out: Stdout) -> Result[Unit, IoError] {
    var number = 1;
    var reading = true;
    while reading {
        match read_line(input)? {
            Some(line) => {
                print(out, to_string(number) + ": " + line);
                number = number + 1;
            }
            None => { reading = false; }
        }
    }
    return Ok(());
}
```

Standard input:

```stdin
first line
second line
```

It prints:

```stdout
1: first line
2: second line
```

It exits with status:

```status
0
```

`read_all(input)` reads everything left in one go.

```papx
function main(input: Stdin, out: Stdout) -> Result[Unit, IoError] {
    let text = read_all(input)?;
    print(out, to_string(len(split_words(text))) + " words");
    return Ok(());
}
```

Standard input:

```stdin
The quick brown fox
jumps over the lazy dog
```

It prints:

```stdout
9 words
```

It exits with status:

```status
0
```

## Writing

`print` writes a text and a line end. `write` writes the text alone. Each works on standard output or standard error, whichever handle it is given.

```papx
function main(out: Stdout, err: Stderr) {
    write(out, "Loading");
    write(out, "...");
    print(out, " done.");
    print(err, "warning: the cache was empty");
}
```

It prints:

```stdout
Loading... done.
```

It writes to standard error:

```stderr
warning: the cache was empty
```

It exits with status:

```status
0
```

Standard output is for the program's answer. Standard error is for messages about the run, so they stay apart when the answer goes into a file or another program.

## Arguments and exit status

```papx
function main(args: List[String], out: Stdout) -> Result[Unit, String] {
    if len(args) == 0 {
        return Err("usage: example.papx NAME...");
    }
    print(out, "Hello, " + join(args, " and ") + ".");
    return Ok(());
}
```

It is run with these arguments:

```args
Ada
Grace
```

It prints:

```stdout
Hello, Ada and Grace.
```

It exits with status:

```status
0
```

Given no arguments, it fails instead.

The same program, run again:

```papx
function main(args: List[String], out: Stdout) -> Result[Unit, String] {
    if len(args) == 0 {
        return Err("usage: example.papx NAME...");
    }
    print(out, "Hello, " + join(args, " and ") + ".");
    return Ok(());
}
```

It writes to standard error:

```stderr
error: usage: example.papx NAME...
```

It exits with status:

```status
1
```

The exit status lets a script or another program tell success from failure without reading the text.

## In English

The English never names a handle. It says "Say", "Read a line" and "on standard error", and the mapping adds the handles.

```papx
function main(out_0: Stdout, err_0: Stderr) {
    print(err_0, "oops");
    print(out_0, "ok");
}
```

It prints:

```stdout
ok
```

It writes to standard error:

```stderr
oops
```

It exits with status:

```status
0
```

Draft English, from the spec case `e10-standard-error`:

```pap e10-standard-error
Say "oops" on standard error.
Say "ok".
```

The English sentence "Read a line" expects a line to be there. The mapping adds a small function that turns "no line left" into a failure.

```papx
function answer_0(in_0: Stdin) -> Result[String, IoError] {
    match read_line(in_0)? {
        Some(line_0) => { return Ok(line_0); }
        None => { return Err(IoError.Failed("standard input")); }
    }
}
function main(in_0: Stdin, out_0: Stdout) -> Result[Unit, IoError] {
    let line = answer_0(in_0)?;
    print(out_0, line);
    return Ok(());
}
```

Standard input:

```stdin
hello
```

It prints:

```stdout
hello
```

It exits with status:

```status
0
```

Draft English, from the spec case `e10-read-a-line`:

```pap e10-read-a-line
Read a line and call it the line.
Say the line.
```
