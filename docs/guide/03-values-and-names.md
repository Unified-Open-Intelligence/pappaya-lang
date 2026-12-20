# Values and names

A program works with values, such as the number 3, and gives them names so that later sentences can use them. In this chapter you make names in two ways: with `Let`, for a value that stays the same, and with `Start`, for a value that changes. Then you meet three names the checker refuses, and read what it says about each.

You need the same tools as in chapter 1: the `pappaya` command to check and run a program, and the pinned `rustc` to build one.

## Names made with Let and with Start

Make a new, empty folder, and save this program in it as `example.pap`. It counts the fruit in a basket:

```pap
Let the apples be 3.
Let the pears be 5.
Let the plums be 4.
Start the total at 0.
Add the apples to the total.
Add the pears to the total.
Add the plums to the total.
Say the total.
```

Run it with:

```command
pappaya run example.pap
```

It prints how many pieces of fruit there are:

```stdout
12
```

It exits with status:

```status
0
```

Here is what the sentences say, from the top:

- `Let the apples be 3.` makes a name, `the apples`, and gives it the value 3. A name made with `Let` keeps its value to the end of the program: no later sentence may change it. The next two sentences make `the pears` and `the plums` in the same way.
- `Start the total at 0.` makes a name, `the total`, and gives it the value 0. A name made with `Start` can change.
- `Add the apples to the total.` changes the total: it adds the value of `the apples` to it. After the three `Add` sentences, the total is 3 and 5 and 4 added up, which is 12.
- `Say the total.` writes the total and then a line end to standard output.

A name may have `the` in front of it, as in `the total`, but `the` is not part of the name: `Add apples to total.` would mean the same as `Add the apples to the total.` This chapter always writes `the`. Each name in this chapter is made by a sentence that is not a numbered step, and such a name can be used in every sentence after that one, to the end of the program.

Use `Let` for a value that is fixed, such as the number of apples, and `Start` for a value that will change, such as a running total.

## Giving a name a new value

`Add` is one way to change a name made with `Start`. `Set` is another: it replaces the value with a new one.

```pap
Start the score at 10.
Set the score to 25.
Say the score.
```

Run it with `pappaya run example.pap`. `Set the score to 25.` puts 25 in place of 10, so it prints:

```stdout
25
```

It exits with status:

```status
0
```

## Hearing the program said back

`pappaya explain` checks a program and then says it back in exact English, one sentence on each line, by fixed rules and with no AI. Save the fruit program again in a new folder:

```pap
Let the apples be 3.
Let the pears be 5.
Let the plums be 4.
Start the total at 0.
Add the apples to the total.
Add the pears to the total.
Add the plums to the total.
Say the total.
```

Ask Pappaya to say it back:

```command
pappaya explain example.pap
```

It prints:

```stdout
Let the apples be 3.
Let the pears be 5.
Let the plums be 4.
Start the total at 0.
Add the apples to the total.
Add the pears to the total.
Add the plums to the total.
Say the total.
```

It exits with status:

```status
0
```

Here the say-back is the program exactly as you wrote it. The say-back is how someone who does not write programs can check what a program does.

## Building the program

The fruit program builds into a binary as chapter 1's program did:

```pap
Let the apples be 3.
Let the pears be 5.
Let the plums be 4.
Start the total at 0.
Add the apples to the total.
Add the pears to the total.
Add the plums to the total.
Say the total.
```

Build it with:

```command
pappaya build example.pap
```

The build prints nothing and leaves one new file, the binary `example`. Run it with `./example`. It prints:

```stdout
12
```

It exits with status:

```status
0
```

## When the checker refuses a name

The checker reads every name before anything runs. Here are three names it refuses.

### Changing a name made with Let

This program makes `the x` with `Let` and then tries to change it:

```pap
Let the x be 1.
Set the x to 5.
```

Check it with:

```command
pappaya check example.pap
```

It writes to standard error:

```stderr
E15 at example.pap, sentence 2 (example.pap:2:1): Set the x to 5.
  the x was made with Let, so it cannot change

```

It exits with status:

```status
3
```

The refusal quotes the sentence that tries the change, sentence 2 on line 2, and the line under it says why. Its heading shows `E15` where a `G` code and its rule stand: the strict code your English becomes refused the change, under its own code `E0200` and rule `R4` in `spec/pappaya-v0.md`, and Pappaya reports it at your sentence in your words. `pappaya check --json` keeps `E0200` and `R4`. To let the value change, make the name with `Start the x at 1.` instead, and the program checks.

### A name that holds a reserved word

Some words join the parts of a sentence, such as `be`, `to`, `of` and `and`. An unquoted name cannot contain these reserved words. This keeps the sentence unambiguous. `the price to pay` holds `to`:

```pap
Let the price to pay be 5.
Say the price to pay.
```

Check it with:

```command
pappaya check example.pap
```

It writes to standard error:

```stderr
G0003 (E5) at example.pap, sentence 1 (example.pap:1:1): Let the price to pay be 5.
  `the price to pay` uses `to`, a reserved word: exact English keeps it for its own forms, so a name in words cannot hold it

```

It exits with status:

```status
3
```

`G0003` is the code for a word that is not valid where it stands, and `E5` is the rule that code belongs to in `spec/english-v0.md`. The message names the reserved word, `to`. Rule E4 of the same file lists every reserved word. Call it `the price` instead, and the program checks.

### A name that no sentence makes

Change the last sentence of the fruit program to `Say the totl.`:

```pap
Let the apples be 3.
Let the pears be 5.
Let the plums be 4.
Start the total at 0.
Add the apples to the total.
Add the pears to the total.
Add the plums to the total.
Say the totl.
```

Check it with:

```command
pappaya check example.pap
```

It writes to standard error:

```stderr
G0005 (E4) at example.pap, sentence 8 (example.pap:8:1): Say the totl.
  nothing named `the totl` exists here: a name is made in an earlier sentence; did you mean `the total`?
  = fix: Say the total.

```

It exits with status:

```status
3
```

As in chapter 1, `G0005` means that no name `the totl` exists where this sentence stands. Rule E4.4 says where each name a program makes exists, so a name made earlier can still be missing at a later point. This time no sentence made it at all: `the totl` is a misspelling of `the total`, and the `= fix:` line shows the sentence that checks.

`pappaya run`, `pappaya explain` and `pappaya build` refuse each of these three programs in the same way as `pappaya check`, with the same lines and status 3. Nothing runs, and `pappaya build` writes no file.
