# Exact English: the sentence forms

**Draft under review.** The examples are checked against the implementation. `crates/pappaya-english/tests/spec_match.rs` checks that every example is read by the parser in an accepted case (the "not terms" row's examples in a refuse case), and that every "said back as" form, and every example said as written ("—"), is what the say-back writes for some accepted case. The rules behind each form are in `english-v0.md`.

Exact English is the English a program is said back in, and the English that compiles with no AI. This is every form. "Said back as" is what the say-back writes when it differs from what a person may write; "—" means it is said as written.

**Style you will see in every say-back**
- A local, parameter, field or constant is said with "the": `the price`, `the age of the patient`. Loop items, case names, options, kinds and procedures are not: `For each p in the prices`, `If it is some score`. A person may leave "the" off a local's name; the say-back always puts it back.
- A name that would read two ways is said in single quotes, exactly as in the strict code: `'wordCount'`, `'a'`. An option is said in words (`small`) unless it would read two ways; then it is quoted with its kind: `'Size.Small'`. If a sentence would still read two ways, **every** name in it comes back quoted.
- A comparison of order always says its boundary: `more than 50 (50 is not included)`. `is` and `is not` have no boundary to say.
- Positions count from 0, and the say-back says so: `the item at position 0 in the xs (counting from 0)`.
- **One line or numbered steps.** A body that is one sentence, and not an if, a loop or a "depending on", is said after a comma on the same line: `If the x is 1, say "one".` Any other body gets numbered steps, and "depending on" always does.
- **Step numbers** go `1.`, `1.1.`, `1.1.1.` and on as deep as the code goes, for example `1.1.1.1.1.1.1. Say the x.` at seven levels. The core caps how deeply code nests (S3), and how many steps fit under that cap depends on what the last step does: 48 nested ifs fit when it says a text term or a name, 47 when it says a whole number, fewer when it says a longer value, and more when it only stops. There is no single limit to learn; a program that goes too deep is refused with the core's own message.
- **Reading files or input.** A procedure that lets a failure to read or write a file, or input, stop it is said with no failure kind (`To load:`); its strict code gives `… or failure of io error`. If its own result is a result, that result is said whole: `giving (number or failure of text) or failure of io error`. A procedure that handles the failure itself, with "depending on", names its kinds like any other procedure.
- **The program itself.** A call to the program's own main is said `'main'`. A procedure you name "main" becomes `main_` in strict code.

**Kinds (E5)**

| Kind | Example | Said back as |
|---|---|---|
| number, decimal, text, true or false, nothing, io error | `number` | — |
| list | `list of numbers`, `list of lists of texts` | — |
| optional (may be missing) | `optional number` | — |
| result (a value or a failure) | `number or failure of text`; inside a list, `list of (number or failure of text)` | — |
| a choice or record you define | `size` | quoted when its words read as a kind (`'OptionalNumber'`) or its plural is another kind's |

Plurals add s (`sizes`), es after s, x, z, ch or sh (`boxes`), and ies for a y after a consonant (`entries`). `optional` goes before the plural (`optional numbers`). A quoted kind's plural is `'Number' values`.

**Terms (E5)**

| Term | Example | Said back as |
|---|---|---|
| whole number | `1200`, `-3`, `twenty-one` | digits: `21` |
| decimal | `1.5`, `-0.25` | digits, never with an exponent |
| text | `"Hello, world"`, with `\n`, `\t`, `\"`, `\\` | — |
| true or false | `true`, `false` | — |
| not terms | `a 5`, `1,200`, `5 pm`, `noon` | refused, or an unknown name |

**Definitions (E9)**

| Form | Example | Said back as |
|---|---|---|
| choice | `Each size is one of: small, medium or large.`; `Each reply is one of: spoken (text) or silent.` | — |
| record | `Each patient has: name (text) and age (number).`; `Each marker has no fields.` | — |
| constant | `The page limit is 8.` | — |
| adjective | `Each number is big when it is more than 50.` | with its note: `(50 is not included)` |
| procedure | `To greet using who (text):`; `To total using prices (list of numbers), giving number:` | — |
| changed parameter | `n (number, changed)`: the procedure changes the caller's value | — |
| taken parameter | `xs (list of numbers, taken)`: the procedure takes the value over, and the caller cannot use it afterwards | — |
| the program's result | `The program gives back number.` | — |
| chapter | `# Prices` | kept by the source map |

**Conditions (E6)**

| Form | Example | Said back as |
|---|---|---|
| more than | `over 5`, `more than 5` | `more than 5 (5 is not included)` |
| less than | `under 5`, `fewer than 5`, `less than 5` | `less than 5 (5 is not included)` |
| at least | `5 or more`, `no less than 5`, `no fewer than 5`, `at least 5` | `at least 5 (5 is included)` |
| at most | `up to 5`, `5 or less`, `5 or fewer`, `no more than 5`, `at most 5` | `at most 5 (5 is included)` |
| equal, not equal | `is exactly 5`, `is 5`, `is not 5`; for lists `are`, `are not` | `is 5`, `is not 5`; lists `are`, `are not`; with true or false, `is exactly true` |
| true or false | `X is true`, `X is false`, `(C) is false` | `is true` tests a value; `is exactly true` compares it with true |
| adjective | `the width is big`, `the width is not big` | — |
| text tests | `contains`, `does not contain`, `starts with`, `does not start with`, `is a digit`, `is not a digit` | — |
| joining | `C and D`, `C or D`, brackets to group; mixing and/or without brackets is refused | — |

**Values (E7)**

| Form | Example | Said back as |
|---|---|---|
| arithmetic | `A plus B`, `A minus B`, `A times B`, `A divided by B` for decimals, `A divided by B (the remainder is dropped)` for whole numbers, `the remainder of A divided by B`, `the negative of V` | fewest brackets; `-3` stays a number, and `the negative of 3` stays a negation |
| text | `A followed by B`, `V as text`, `the number of characters in T`, `the part of T from A to B (B is not included)` | — |
| text to number | `the number written in T` (an optional number) | — |
| text to number with a fallback | `the number written in T, or Y if there is none`, only as the whole value of a Let or Start; Y runs only when T holds no number | Y in brackets unless it is a term or a name: `or (the result of fallback (stopping on failure)) if there is none` |
| lists | `a list of 1, 2 and 3`, `an empty list`, `an empty list of texts`, `the number of items in L`, `the item at position 0 in L` | `Start the xs (list of texts) at an empty list.` |
| records | `a new patient with name "Ann" and age 4`, `a new marker`, `the age of the patient` | — |
| options | `small`, `spoken with "hi"` | `'Size.Small'` when it would read two ways |
| optional and result | `some 3`, `no value`, `success with V`, `success`, `failure with V`, `nothing` | — |
| a call's value | `the result of P using V1 and V2` for a P that cannot fail; `the result of P using V1 (stopping on failure)`, where a failure stops the procedure it is in too; `the outcome of P using V1 and V2`, which keeps a failure as P's value | — |
| a call's outcome | `the outcome of P using …`: the success or failure itself, kept as a value | — |
| inside a success | `the success of V`: the value inside a success; a failure stops the procedure | — |
| built-ins | `the result of split words using the line`; `the result of contains using "abc" and "a"` | a built-in with its own phrase is said by the phrase: `whether "abc" contains "a"` |
| a condition as a value | `whether C` | — |

**Statements (E8)**

| Form | Example | Said back as |
|---|---|---|
| let, start, set | `Let the x be 1.`, `Let the x (optional number) be no value.`, `Start the x at 1.`, `Set the x to 5.` | — |
| add | `Add 1 to the count.`, `Add "a" to the names.`; each position in the place is a term or a name | a push at a worked-out position is said as a call: `Push using (the item at position (0 plus 0) in the xs (counting from 0)) and 2.` for `Push using the item at position (0 plus 0) in the xs and 2.` |
| if | `If C, S.`, `If C:` with steps, `Otherwise, S.`, `Otherwise, if D, S.`, `Otherwise, do nothing.` | — |
| if on one line | `If C, S; otherwise, S2.` | two sentences |
| loops | `For each p in the prices, S.`, `For each n from 1 to 3, S.`, `While C, S.` | `For each n from 1 to 3 (both ends included and worked out once), S.` When the start is past the end: `(nothing runs because 3 is more than 1)` for `For each n from 3 to 1, S.` |
| cases | `Depending on V:` then numbered cases: `1. If it is small, S.`, `If it is spoken with t, S.`, `If it is some n`, `If it is no value`, `If it is success with v`, `If it is failure with anything`, `If it is 3`, `Otherwise, S.` | — |
| cases on one line | `Depending on V: if it is A, S; if it is B, S2.` | numbered steps |
| calls | `Greet.`, `Greet using "Bo".`; `Check using 5.` passes check's failure on when check fails the same way as the procedure it is in | `Work out the result of check using 1 (stopping on failure).` when it passes the failure on |
| | `Work out the outcome of check using 5.` runs check, throws its outcome away, failure included, and goes on | said for every call to a procedure that gives a result, when its strict call does not pass the failure on |
| | `Work out V.` | — |
| endings | `Give back V.`, `Give back failure with V.`, `Give back success with (failure with V).`, `Stop.`, `Do nothing.` | — |

**Input and output (E10)**

| Form | Example | Said back as |
|---|---|---|
| say | `Say V.`, `Say V on standard error.`, `Say V without a line end.`, `Say V on standard error without a line end.` | `Say 4.` for `Say 4 as text.` |
| ask and read | `Ask "Name?" and call the answer the name.`, `Read a line and call it the line.`, `Read the rest of the input and call it the text.` | a say of a quoted text on standard output, right before a read of a line in the same list, is said as one ask; a worked-out prompt, or a read of the rest of the input, is not |
| files | `Read the file "a.txt" and call it the note.`, `Write V to the file "a.txt".`, `Rename the file "a.txt" to "b.txt".` | — |
| values | `the next line of the input`, `the rest of the input`, `the contents of the file T`, `the outcome of writing V to the file T`, `the outcome of renaming the file T to U`, `the outcome of saying V`, `the arguments` | — |
| io errors | `missing`, `denied`, `binary`, `failed`, each with the path | a defined option with one of these names is quoted |

**What to look at closely**, each with a recommendation:
1. **Quoted names** such as `'wordCount'` and `'Size.Small'`. *Keep: they are what lets every strict name be said.*
2. **"The" before names but not before loop items** (`add p to the sum`). *Keep: in the say-back it tells an item from a local at a glance; the reader accepts a local without it.*
3. **Deep step numbers** (as deep as the core's nesting cap allows). *Keep, and write named procedures instead, as E16 does.*
4. **Times, dates, money with cents, people and roles have no forms**, because the core has no such kinds. *Keep until the standard library adds them as procedures.*
