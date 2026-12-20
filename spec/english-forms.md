# Exact English sentence forms

Use these tables to write a `.pap` file and read the explanation Pappaya gives back. The [exact English chapter](english-v0.md) defines the numbered rules. The compiler reads these forms without AI.

## Try four alternative spellings

Save this program as `total.pap`. It starts at 1, adds 3 and prints two lines, first `big` and then `4`.

```pap
Start the total at 1.
Increase the total by 3.
If the total is greater than 3, print "big".
Show total.
```

Run `pappaya explain total.pap` to see how the compiler read it.

```pap
Start the total at 1.
Add 3 to the total.
If the total is more than 3 (3 is not included), say "big".
Say the total.
```

The explanation turns `Increase` into `Add`, `greater than` into `more than`, and both `Print` and `Show` into `Say`. The boundary note tells you what happens at exactly 3. Change the amount added from 3 to 2 and run `pappaya run total.pap`. Only `3` should appear.

### When a name takes priority

A reading of the whole sentence that uses your own names, adjectives or procedures, or a core built-in, takes priority over these four alternatives (E4.3 and E11.2). Try this second program on its own.

```pap
To show total:
1. Say "the procedure ran".

Let the total be 5.
Show total.
```

Here `Show total.` calls the procedure and prints `the procedure ran`. The explanation keeps `Show total.` as written. To print the value 5 instead, write `Say the total.`

## How to use the tables

Read **Example** as a sentence or a part you can put in one. **Said back as** shows the wording Pappaya uses in its explanation. A dash (—) means the wording stays the same.

In a pattern, replace `V` with a value, `C` with a condition, `S` with a statement and `P` with a procedure name. For example, `If C, S.` can become `If the total is 4, increase the total by 1.` Numbers distinguish separate parts such as `V1` and `V2`.

## Kinds (E5)

| Kind | Example | Said back as |
|---|---|---|
| number, decimal, text, true or false, nothing, io error | `number` | — |
| list | `list of numbers`, `list of lists of texts` | — |
| optional (may be missing) | `optional number` | — |
| result (a value or a failure) | `number or failure of text` or, inside a list, `list of (number or failure of text)` | — |
| a choice or record you define | `size` | quoted when its words read as a kind (`'OptionalNumber'`) or its plural is another kind's |

Plurals add s (`sizes`), es after s, x, z, ch or sh (`boxes`), and ies for a y after a consonant (`entries`). `optional` goes before the plural (`optional numbers`). A quoted kind's plural is `'Number' values`.

## Terms (E5)

| Term | Example | Said back as |
|---|---|---|
| whole number | `1200`, `-3`, `twenty-one` | digits, as in `21` |
| decimal | `1.5`, `-0.25` | digits, never with an exponent |
| text | `"Hello, world"`, with `\n`, `\t`, `\"`, `\\` | — |
| true or false | `true`, `false` | — |
| not terms | `a 5`, `1,200`, `5 pm`, `noon` | refused, or an unknown name |

## Definitions (E9)

| Form | Example | Said back as |
|---|---|---|
| choice | `Each size is one of: small, medium or large.`, `Each reply is one of: spoken (text) or silent.` | — |
| record | `Each patient has: name (text) and age (number).`, `Each marker has no fields.` | — |
| constant | `The page limit is 8.` | — |
| adjective | `Each number is big when it is more than 50.` | with the boundary note `(50 is not included)` |
| procedure | `To greet using who (text):`, `To total using prices (list of numbers), giving number:` | — |
| changed parameter | `n (number, changed)` lets the procedure change the caller's value | — |
| taken parameter | `xs (list of numbers, taken)` gives the procedure the value. The caller cannot use it again. | — |
| the program's result | `The program gives back number.` | — |
| chapter | `# Prices` | kept by the source map |

## Conditions (E6)

The comparison phrases follow “is” or “are”. Check the boundary note to see whether the limit itself counts.

| Form | Example | Said back as |
|---|---|---|
| more than | `over 5`, `more than 5` | `more than 5 (5 is not included)` |
| greater than | `greater than 3` | `more than 3 (3 is not included)` |
| less than | `under 5`, `fewer than 5`, `less than 5` | `less than 5 (5 is not included)` |
| at least | `5 or more`, `no less than 5`, `no fewer than 5`, `at least 5` | `at least 5 (5 is included)` |
| at most | `up to 5`, `5 or less`, `5 or fewer`, `no more than 5`, `at most 5` | `at most 5 (5 is included)` |
| equal, not equal | `is exactly 5`, `is 5`, `is not 5`. Lists use `are` and `are not`. | `is 5`, `is not 5`. Lists use `are` and `are not`. A comparison with true becomes `is exactly true`. |
| true or false | `X is true`, `X is false`, `(C) is false` | `is true` tests a value. `is exactly true` compares it with true. |
| adjective | `the width is big`, `the width is not big` | — |
| text tests | `contains`, `does not contain`, `starts with`, `does not start with`, `is a digit`, `is not a digit` | — |
| joining | `C and D`, `C or D`. Use brackets when mixing and with or. Otherwise the compiler refuses the condition. | — |

## Values (E7)

| Form | Example | Said back as |
|---|---|---|
| arithmetic | `A plus B`, `A minus B`, `A times B`, `A divided by B` for decimals, `A divided by B (the remainder is dropped)` for whole numbers, `the remainder of A divided by B`, `the negative of V` | as few brackets as possible. `-3` stays a number, and `the negative of 3` stays a negation |
| text | `A followed by B`, `V as text`, `the number of characters in T`, `the part of T from A to B (B is not included)` | — |
| text to number | `the number written in T` (an optional number) | — |
| text to number with a fallback | `the number written in T, or Y if there is none`, only as the whole value of a Let or Start. Y runs only when T holds no number. | Y needs brackets unless it is a term or a name, as in `or (the result of fallback (stopping on failure)) if there is none` |
| lists | `a list of 1, 2 and 3`, `an empty list`, `an empty list of texts`, `the number of items in L`, `the item at position 0 in L` | `Start the xs (list of texts) at an empty list.` |
| records | `a new patient with name "Ann" and age 4`, `a new marker`, `the age of the patient` | — |
| options | `small`, `spoken with "hi"` | `'Size.Small'` when it would read two ways |
| optional and result | `some 3`, `no value`, `success with V`, `success`, `failure with V`, `nothing` | — |
| a call's value | `the result of P using V1 and V2` when P cannot fail. Use `the result of P using V1 (stopping on failure)` to let failure stop the enclosing procedure too. Use `the outcome of P using V1 and V2` to keep the failure as a value. | — |
| a call's outcome | `the outcome of P using …` keeps the success or failure as a value. | — |
| inside a success | `the success of V` extracts the value inside a success. A failure stops the procedure. | — |
| built-ins | `the result of split words using the line`, `the result of contains using "abc" and "a"` | a built-in with its own phrase uses it, as in `whether "abc" contains "a"` |
| a condition as a value | `whether C` | — |

## Statements (E8)

Use “Let” for a value that stays fixed and “Start” for one you can change. “Add” and “Increase” can add to a number or decimal, or append an item to a list.

| Form | Example | Said back as |
|---|---|---|
| let, start, set | `Let the x be 1.`, `Let the x (optional number) be no value.`, `Start the x at 1.`, `Set the x to 5.` | — |
| add | `Add 1 to the count.`, `Add "a" to the names.` Each position in the destination must be a term or a name. | a push at a calculated position becomes a call, as in `Push using (the item at position (0 plus 0) in the xs (counting from 0)) and 2.` for `Push using the item at position (0 plus 0) in the xs and 2.` |
| increase | `Increase the total by V.` | `Add V to the total.` |
| if | `If C, S.`, `If C:` with steps, `Otherwise, S.`, `Otherwise, if D, S.`, `Otherwise, do nothing.` | — |
| if on one line | `If C, S; otherwise, S2.` | two sentences |
| loops | `For each p in the prices, S.`, `For each n from 1 to 3, S.`, `While C, S.` | `For each n from 1 to 3 (both ends included and worked out once), S.` When the start is past the end, the explanation adds `(nothing runs because 3 is more than 1)` for `For each n from 3 to 1, S.` |
| cases | `Depending on V:` then numbered cases such as `1. If it is small, S.`, `If it is spoken with t, S.`, `If it is some n`, `If it is no value`, `If it is success with v`, `If it is failure with anything`, `If it is 3`, `Otherwise, S.` | — |
| cases on one line | `Depending on V: if it is A, S; if it is B, S2.` | numbered steps |
| calls | `Greet.`, `Greet using "Bo".` and `Check using 5.` The last call passes a failure on if the enclosing procedure has the same failure kind. | `Work out the result of check using 1 (stopping on failure).` when it passes the failure on |
| discard an outcome | `Work out the outcome of check using 5.` runs check, throws its outcome away, failure included, and goes on | said for every call to a procedure that gives a result, when its strict call does not pass the failure on |
| evaluate a value | `Work out V.` | — |
| endings | `Give back V.`, `Give back failure with V.`, `Give back success with (failure with V).`, `Stop.`, `Do nothing.` | — |

## Input and output (E10)

Use “Say”, “Print” or “Show” for text or a whole number. Use “Say” for standard error or to leave off the line ending.

| Form | Example | Said back as |
|---|---|---|
| say | `Say V.`, `Say V on standard error.`, `Say V without a line end.`, `Say V on standard error without a line end.` | `Say 4.` for `Say 4 as text.` |
| print | `Print "hello".` | `Say "hello".` |
| show | `Show the total.` | `Say the total.` |
| ask and read | `Ask "Name?" and call the answer the name.`, `Read a line and call it the line.`, `Read the rest of the input and call it the text.` | A quoted prompt sent to standard output immediately before reading a line in the same list becomes one ask. A calculated prompt or a read of the rest of the input stays separate. |
| files | `Read the file "a.txt" and call it the note.`, `Write V to the file "a.txt".`, `Rename the file "a.txt" to "b.txt".` | — |
| values | `the next line of the input`, `the rest of the input`, `the contents of the file T`, `the outcome of writing V to the file T`, `the outcome of renaming the file T to U`, `the outcome of saying V`, `the arguments` | — |
| io errors | `missing`, `denied`, `binary`, `failed`, each with the path | a defined option with one of these names is quoted |

## Reading an explanation

- **Names (E4).** A local, parameter, field or constant gets “the”, as in `the price` or `the age of the patient`. You can leave it off a local when writing. Loop items, case names, options, kinds and procedures appear without it, as in `If it is some score`. In `For each p in the prices, add p to the sum.`, the item is `p` and the local is `the sum`.
- **Quoted names.** A name with two possible readings comes back in single quotes with its strict spelling, as in `'wordCount'` or `'a'`. An option can appear as `small`. If it needs quoting, its kind goes inside the quotes too, as in `'Size.Small'`. If the sentence would still have two readings, every name in it gets quoted.
- **Boundaries and positions.** An ordered comparison states whether the limit counts, as in `more than 50 (50 is not included)`. Equality and inequality with `is` and `is not` need no boundary note. Positions start at 0, as in `the item at position 0 in the xs (counting from 0)`.
- **One line or steps (E3 and E12).** A body with one simple sentence follows a comma, as in `If the x is 1, say "one".` A longer body or one containing an if, a loop or a “depending on” gets numbered steps. A “depending on” always gets steps.
- **Nesting.** Step numbers grow from `1.` to `1.1.` to `1.1.1.` and continue as far as the core permits. At seven levels a step looks like `1.1.1.1.1.1.1. Say the x.` The last step affects how deep you can nest code (S3). You can nest 48 ifs around a sentence that says a text term or name, 47 around one that says a whole number, fewer around a longer value and more around a stop. If the program exceeds the limit, the core reports it. Move a group of steps into a named procedure, as in [the worked program](english-v0.md#a-worked-program) (E16).
- **Input and output (E10).** When a read or write failure can stop a procedure, its explanation can omit the failure kind, as in `To load:`. The strict code gives `… or failure of io error`. If the procedure itself returns a result, the explanation gives the whole kind, as in `giving (number or failure of text) or failure of io error`. A procedure that handles failure with “depending on” names its kinds as usual.
- **The entry point.** A call to the program’s own main comes back as `'main'`. A procedure you name “main” becomes `main_` in strict code.

For dates, times, money with cents, people and roles, define the data and procedures you need. The core has no dedicated kinds for them.
