# Records and choices

A file report needs two different kinds of information. For each entry we want **both** a name and a size. For its size class we want **one** of three labels. Use a record to keep fields together and a choice to say which label applies.

Work in a new, empty folder for each example. Save the program as `example.pap`. The working examples are written as `pappaya explain example.pap` says them back.

## A report with three classes

Here we supply the entries ourselves. A size of zero means empty, a positive size up to and including 6 means small, and a size above 6 means large. Watch what happens to the note, right on the boundary.

```pap
Each entry has: name (text) and size (number).
Each size class is one of: empty, small or large.
To classify using e (entry), giving size class:
1. If the size of the e is 0, give back empty.
2. If the size of the e is at most 6 (6 is included), give back small.
3. Give back large.
Let the draft be a new entry with name "draft" and size 0.
Let the note be a new entry with name "note" and size 6.
Let the photo be a new entry with name "photo" and size 7.
For each e in a list of the draft, the note and the photo:
1. Depending on the result of classify using e:
1.1. If it is empty, say the name of e followed by " is empty".
1.2. If it is small, say the name of e followed by " is small".
1.3. If it is large, say the name of e followed by " is large".
```

Use this command.

```command
pappaya run example.pap
```

It prints

```stdout
draft is empty
note is small
photo is large
```

The exit status is

```status
0
```

`Each entry has` names the fields of the record. `Each size class is one of` lists the options of the choice. The procedure takes a whole entry, looks at its size and gives back one option. A step that gives back an answer ends that call. That is why the first step takes care of zero before the second step tests the upper limit.

The loop visits each entry in order. On each turn `Depending on` runs the step for the option the procedure gave back. The note has size 6, so it goes through the small case.

## Missing a case

Remove the last step of the loop. Try `pappaya check example.pap`, `pappaya run example.pap` and `pappaya build example.pap`.

```pap
Each entry has: name (text) and size (number).
Each size class is one of: empty, small or large.
To classify using e (entry), giving size class:
1. If the size of the e is 0, give back empty.
2. If the size of the e is at most 6 (6 is included), give back small.
3. Give back large.
Let the draft be a new entry with name "draft" and size 0.
Let the note be a new entry with name "note" and size 6.
Let the photo be a new entry with name "photo" and size 7.
For each e in a list of the draft, the note and the photo:
1. Depending on the result of classify using e:
1.1. If it is empty, say the name of e followed by " is empty".
1.2. If it is small, say the name of e followed by " is small".
```

All three commands give the same message on standard error.

```stderr
E15 at example.pap, sentence 11 (example.pap:11:1): 1. Depending on the result of classify using e:
  this depending on has no case for large, and no Otherwise

```

The exit status is

```status
3
```

The report needs a case for every option, even if today's entries happen to be small or empty. Restore the step for `large`, or use `Otherwise` to cover all remaining options together. In the report from `pappaya check --json example.pap` this is `E0105` under rule `R7`.

## Changing one field

Use `Start` for an entry you want to change. Run this program with the same command as the first report.

```pap
Each entry has: name (text) and size (number).
Start the entry at a new entry with name "note" and size 6.
Say the size of the entry.
Set the size of the entry to 0.
Say the size of the entry.
```

It prints

```stdout
6
0
```

The exit status is

```status
0
```

`Set` changed the size. The name is still `"note"`.

## Finding large entries and keeping nonempty ones

We want to see the names above the limit and count how many entries are worth keeping. Start an empty list and add the entries you want as you go.

```pap
Each entry has: name (text) and size (number).
Let the draft be a new entry with name "draft" and size 0.
Let the note be a new entry with name "note" and size 6.
Let the photo be a new entry with name "photo" and size 7.
Start the kept (list of entries) at an empty list.
For each e in a list of the draft, the note and the photo:
1. If the size of e is more than 6 (6 is not included), say the name of e.
2. If the size of e is not 0, add e to the kept.
Say the number of items in the kept.
```

It prints

```stdout
photo
2
```

The exit status is

```status
0
```

The two tests do different jobs on the same turn. Only the photo is over 6. Both the note and the photo have a size other than zero, so the new list keeps those two and leaves out the draft. The original entries stay as they were.
