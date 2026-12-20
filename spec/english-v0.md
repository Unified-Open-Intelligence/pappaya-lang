# Pappaya specification, v0: the exact English chapter

## What this is

A `.pap` file is a program in **exact English**. The reader accepts a fixed set of [sentence forms](english-forms.md). You or an agent can write the file. The compiler uses no AI and cannot translate a free-form request.

1. **Write and check.** Save the [worked example](#a-worked-program) as `grades.pap`. Run `pappaya check grades.pap`. The reader maps the sentences to [strict Pappaya](pappaya-v0.md) by E14. Once the reader has built that program, the checker checks it against the core rules.
2. **Read it back.** Run `pappaya explain grades.pap`. The **say-back** is the compiler’s wording of the program (E12). Compare it with the intended rule. At a pass mark of 50, `at least 50` includes 50 and `more than 50` excludes it. Both programs can pass the checker.
3. **Check the limits.** A strict `.papx` program can pass `check` even when its English would exceed the reader’s limits. In that case `explain` prints no program and exits with status 3 (E13.2).

**Proposed translator and approval lock.** In this proposal a person confirms the explanation of an AI draft. The lock then records the person's English, the strict code, the say-back, the model and glossary that produced them, and the source map (E13.3). A change to any of them asks for approval again. Builds never run the translator. Neither feature ships today.

Rules are numbered **E1** to **E16**, and the cases in `spec/english-conformance/` cite them. English refusals have `G` codes, listed at the end. Core errors retain their `P` or `E` codes in JSON (E15.2). Libraries add procedures, said with the call form (E8), never sentence forms.

## Text

**E1 Files, chapters and no comments.** A program is written in `.pap` files, in UTF-8.
1. A program is one `.pap` file, or a folder of `.pap` files whose main file is `main.pap`. A file whose name starts with a dot, such as an editor's lock file or `._main.pap`, is hidden and is not part of the program, and neither is a folder inside the program's folder, whatever its name. A byte order mark at the very start of a file says how it is stored and is not part of its text; anywhere else it is a character like any other.
2. Definitions (E9) may sit in any file and mean the same in all of them; their order does not matter. Statements (E8, E10) sit only in the main file, and a statement anywhere else is `G0007`.
3. A heading is a line made of `#`, one space and a title. The title is read in Unicode normalisation form NFC, so a letter written as a base letter and a combining mark (`e` and U+0301) is the one letter NFC makes of them (`é`). A title is one or more words, separated by single spaces, that starts with a letter; a word is a letter or digit followed by letters, digits and combining marks (General_Category M), so `# हिन्दी` and `# Ϊ́` are titles. A heading starts a chapter, which runs to the next heading or the end of the file. Text before a file's first heading is the file's opening chapter, which has no title. Two chapters with one title in a program are `G0006`; its refusal names the chapter by its NFC title and quotes the heading as it was written. Two titles are one title when Unicode's canonical caseless match makes them equal: each is decomposed (NFD), folded by the C and F mappings of CaseFolding.txt and decomposed again, with the case folding of Unicode 18.0.0. So `# Prices` and `# PRICES` are one title, and so are `# Σ` and `# ς`, `# Straße` and `# STRASSE`, `# ﬀ` and `# FF`, `# ΐ` and `# Ϊ́`, `# X꟎` and `# X꟏`, and the Cherokee `# Ꭰ` and `# ꭰ` (both fold to `Ꭰ`); the dotless `ı` and `i` stay two letters, as that folding keeps them.
4. A title is part of the program: the source map keeps it (E13.3), the say-back says it, and every diagnostic names the chapter by its title (E15). It does not change what the program does, and strict code has no chapters.
5. **Pappaya English has no comments**. Every line that is not blank is a heading, a numbered step (E3) or part of a sentence, and every one is read. A line that is none of these, such as `#Prices`, `## Prices` or `// note`, is `G0001`.

**E2 Sentences.** These rules apply outside double quotes.
1. Letter case does not matter: a word is read as Unicode's lowercase mapping writes it, so `Say` and `SAY` are one word (titles are compared by full case folding, E1.3). Any run of white space (spaces, tabs, line ends and any other Unicode white space, such as a no-break space pasted from a document) counts as one space. Inside quotes, text is kept exactly.
2. A sentence ends at a full stop followed by a space or a line end, or at a colon that ends a line. It also ends at the end of a paragraph: a blank line, a heading, a numbered line (E3) or the end of the file. The last full stop of a paragraph may be left out. A full stop inside a number (`1.5`), inside quotes or inside single quotes (E4.2) ends nothing, nor does the step number that starts a line (E3), nor a colon inside a line. Splitting comes first and never looks at words: `Dr.`, `St.` and `p.m.` outside quotes end a sentence.
3. A sentence's place is its file, its chapter, its number in that chapter (counting from 1, steps included), and the line and column where it starts. A step starts at its number.

**E3 Numbered steps.** A sentence that ends with a colon owns the numbered steps that follow it. Only "if", "Otherwise", "for each", counting, "while", "depending on", a case and a procedure (E8, E9) may end with a colon.
1. A step is a line that starts, after any spaces, with a step number and a space. The steps a sentence owns are numbered `1.`, `2.`, `3.` with none missing when the owner is not a step; when the owner is step `N.`, they are `N.1.`, `N.2.` and so on, so `2.1.3.` is the third step owned by step `2.1.`. An "Otherwise" for step `N.` repeats its number (`N. Otherwise, S.`), and the steps an Otherwise owns are numbered afresh under it; only a step after step `N.` can repeat it, so a first step is never `0. Otherwise`. A case never repeats a number: a catch-all case (`N. Otherwise, S.` under "depending on") takes the next case number. Any other number is `G0007`.
2. Each step is one sentence, which may run onto the lines below it. A list ends at the first sentence that is not numbered at its level or deeper, and at a heading: a step belongs only to an owner in its own chapter, so a numbered line after a heading has no owner unless a colon sentence in that chapter owns it.
3. A step is a statement, or a case if its owner is "depending on". A definition used as a step is `G0007`. Steps nest as deep as the mapped strict code allows (S3): each owned list adds two levels, and code nested too deeply is the core's `P0008`, reported at the sentence that holds the deepest node. A Say adds two levels below its step, and a Say of a number three, so 48 nested ifs may end in a Say of a text term or a name, and 47 in a Say of a whole number term or name; a longer value in the Say adds the levels of its own operators and phrases.
4. A colon sentence with no steps after it, and a numbered line with no owner, are `G0007`. When every numbered line under a colon sentence stands where none of its steps belongs (`2.` or `1.1.` where `1.` belongs), the sentence has no steps: its one refusal says so and names the number that belongs there, and those lines give no refusal of their own (E15.3). Under a sentence that has steps, a line out of order is refused at that line. `Do nothing.` as the only step of a list, or as the statement after a comma, is an empty block.

## Words

**E4 Names.** A name is one or more words, each a letter `a` to `z` followed by any letters and digits ("price", "word count", "mp3 player"), or a quoted name (2). Letter case is ignored, and a leading "the" is not part of the name. No word has a built-in meaning as a person or a role: "the caller" is a name like any other.
1. These words are reserved, and a name holding one is `G0003`: a, an, and, anything, are, arguments, as, at, be, by, contain, contains, contents, divided, does, failure, false, followed, from, giving, if, in, included, is, it, minus, negative, next, no, not, nothing, of, on, or, otherwise, outcome, plus, position, remainder, rest, result, saying, some, starts, success, the, times, to, true, using, whether, with, without, writing. They are the joining words and the first words of the phrases of E6, E7 and E10, apart from "number", "item", "part" and "greater", whose phrases need a second fixed word ("of items in", "at position", "from", "than"); so no name can make a second reading of a phrase. A name holding a number (a word of digits, or a number word of E5) or a limit word (E6) is `G0004`. The first word of a procedure's name may not be the first word of a statement form in E8 or E10, nor `do` (`G0003`), except rename and the near forms (E11.2), which came later: a procedure `rename file` keeps its calls, and beside it the rename sentence and value are `G0006`. A name is checked in that order: reserved words, then numbers and limit words, then whether it exists.
2. **Quoted names.** A strict name between single quotes names exactly that strict name: `'wordCount'`, `'next_1'`; an option, when it is quoted, is always quoted with its kind: `'Size.Small'`. Rule 1 and the kind-word rule of 3 do not apply inside the quotes. A quoted name is one strict name (S1) of the case strict code wants where it stands: a lower name (a small letter or `_` first) for a local, parameter, field or procedure, and an upper name for a kind, option or constant. `_` alone, a keyword and a word reserved for effects are never names, and `None`, `Some`, `Ok` and `Err` never name a kind or constant, nor an option quoted alone; quoted with its kind, as strict code writes it, an option may be any upper name (`'Choice.None'`). Any other quoted name, and a single quote with no closing one, are `G0003`. A quoted name strict code allows is allowed, a built-in function's name included (`'len'`).
3. Names live in four sets: kinds (choices and records), adjectives, procedures and values. Values are locals, parameters, fields, options and constants. Options, constants, adjectives and procedures each name one thing in the whole program, and no two of them may share a name (`G0006`); a kind may share a name with anything but another kind, because kinds appear only where a kind is written and after "a new". A procedure may not have a built-in's spoken name (E7.1, `G0006`), nor be named `'main'`, which names the program's own `main` (E14.2, `G0006`); a quoted constant may not be a kind's strict name (`G0006`), since it maps to that name itself; two choices may share an option's name only when each use is quoted with its kind. The io error options of E10.1 count as options here, so a defined option named missing, denied, binary or failed is always quoted with its kind. A local or parameter written in words may not share a name with an option, a constant or an adjective (`G0006`), but it may share a kind's name. A quoted local or parameter names only its strict name and is always written quoted, so it never shares a name in this sense: `'fee_'` beside the constant fee is allowed, while `the fee` as a local is not. The kind words of E5 may not name a kind (`G0006`). Items, counters and bound names are locals. "The arguments" is a fixed phrase (E10), not a name.

   **New names** never break or change a program that worked before them. The built-ins of the core's list keep their spoken names, so a procedure named with one is `G0006` (`To trim using t (text), giving text:`, case `e4-procedure-named-like-a-built-in`). "To lower" stays `G0003` (case `e4-procedure-named-to-lower`): it holds the reserved word "to", and the reserved-word check of E4.1 rightly runs before the built-in-name check, so trim, not to lower, is the `G0006` case. A built-in added to the core later is not reserved (R11): a procedure may have its spoken name, and a call through that name reaches the procedure; where the program defines no such procedure, the call reaches the built-in, which English finds in the same lookup as the core's built-ins.

   An English synonym or phrase added later never adds a reserved word (E4.1). Where it would give a sentence a second reading, a reading of the whole sentence through the program's own names and the core's built-ins wins, whatever words the synonym spans: `Greet using the result of trim using " Bo ".` keeps its one reading beside a synonym for "greet using the result of trim". Two synonyms with one spelling give a sentence that uses them two readings (`G0002`).

   A synonym lands only when, with every reading kept, it gives no sentence of the regression corpus a second reading and changes none of its strict code, say-back or output. The corpus is every accepted program in `conformance/` and in these cases (each `.pap` file, folder or `says:` program, and its `.papx` or `strict:` code), every program of the guide with its English drafts, and every example run; `crates/pappaya-cli/tests/new_names.rs` checks it with a test-only synonym, which only a test build can add. A later built-in or synonym can become reserved only in a later edition, with a migration a program opts into.
4. **Scopes.** A local made by a sentence of the main file that is not a step exists from that sentence to the end of the program's statements. A local made by a step exists from that step to the end of its list, including the steps nested under that step and under the steps after it. A local made by the statement after a comma exists only in that statement. A parameter exists in its procedure's steps, an item or counter only in its loop, and a case's bound names only in its case. A definition exists everywhere. Using a name where it does not exist is `G0005`. A local reused in its own scope is the core's `E0113`.

**E5 Terms and kinds.** Each slot of a form takes one kind of value.
- **Whole numbers:** digits, with an optional `-` directly before them (`-3`, `1200`), or the number words zero to ninety-nine (`twenty-one` or `twenty one`). "A" and "an" are never numbers. A comma with a digit directly before and after it, anywhere outside quotes, is `G0003`. A number outside the core's Int (S1) is `G0003`.
- **Decimals:** digits, `.`, digits, with an optional `-` directly before them (`1.5`, `-0.25`). A decimal that is not finite as a core Float is `G0003`.
- **Text:** characters between double quotes on one line, with the core's escapes `\n`, `\t`, `\"` and `\\` (S1); any other `\`, and any character the core refuses, is `G0003`. Every other character is kept as written, control characters such as a tab included, as the core keeps them. Text is exact: case and spaces are kept, and two texts are the same only when every character is.
- **True or false:** the words `true` and `false`.
- Times of day, dates and lengths of time are not terms: `5 pm` and `1 pm` are `G0003`, and `midnight` or `noon` is a name like any other.

The kinds are: number, decimal, text, true or false, nothing, io error (E10), a choice kind, a record kind, `list of K` with K in the plural, `optional K` for a value that may be missing, and `K or failure of E` for a result that holds a K or fails with an E. The plurals are: numbers, decimals, texts, true or false values, nothing values, io errors, a defined kind with s added to its last word (es after s, x, z, ch or sh, and ies for a y after a consonant), `lists of K`, and `optional` before the plural of K. A quoted kind's plural is the quoted kind and `values`: `list of 'Number' values`. A result kind inside another kind is put in round brackets and keeps its singular: `list of (number or failure of text)`. Two kinds with one plural are `G0006`.

Every value has one kind, and every slot, operand, list item, field, argument and change takes one kind. A value of the wrong kind is `G0009` in these places: "plus" with text on both sides, "followed by" with anything but text on either side, "add" to a text, "the number of items in" anything but a list, "the number of characters in" anything but a text, an empty list of a written kind given where a list of another kind is wanted, however many brackets and values it is wrapped in, a call statement that would drop a failure, and a note missing where E7.2 or E14.5 needs one. Everywhere else it is the core's own code and rule, reported at the sentence (E15.2): for example `E0100 (R1)`, `E0115 (R8)` for "for each" over a text, and `E0116 (R1)` for an item of a text.

## Values and conditions

**E6 Comparisons and conditions.** A comparison has one exact boundary. These phrases follow "is" or "are" in a condition.

| Phrase, where N is a value | Strict | Is N itself included? |
|---|---|---|
| more than N, over N, greater than N | `> n` | no |
| less than N, fewer than N, under N | `< n` | no |
| at least N, no less than N, no fewer than N, N or more | `>= n` | yes |
| at most N, no more than N, up to N, N or less, N or fewer | `<= n` | yes |
| exactly N, or N alone | `== n` | yes |

1. The limit words are: more, less, fewer, over, under, least, most, up, exactly, once and twice.
2. A comparison may be followed by its **boundary note**: `(N is not included)` for the first two rows and `(N is included)` for the next two, where N is written as in the comparison. A note whose N differs from the comparison's is `G0003`, and a note that contradicts its phrase gives the sentence two meanings (`G0002`). A note, like everything in round brackets, is never split by the form around it.
3. The conditions are:

| Condition | Strict |
|---|---|
| `X is P`, `X are P`, with a phrase P from the table | `x OP n` |
| `X is not V`, `X are not V` | `x != v` |
| `X is W`, `X is not W`, with an adjective W (E9) | `is_w(x)`, `not is_w(x)` |
| `X contains Y`, `X does not contain Y` | `contains(x, y)`, `not contains(x, y)` |
| `X starts with Y`, `X does not start with Y` | `starts_with(x, y)`, `not starts_with(x, y)` |
| `X is a digit`, `X is not a digit` | `is_digit(x)`, `not is_digit(x)` |
| `X is true`, `X is false`, for a value X of kind true or false | `x`, `not x` |
| `(C) is false`, for a condition C | `not (c)` |
| `true`, `false` | `true`, `false` |
| `C and D`, `C or D` | `c and d`, `c or d` |

After a plain "is", `true` and `false` are the tests of the table; as N after "exactly", or as V after "is not", they are values compared with `==` and `!=`.

4. Conditions are grouped with round brackets: `(the fee is more than 50 and the fee is less than 80) or the fee is 0`. A chain of one joining word groups from the left. A condition that joins with both "and" and "or" outside brackets is `G0002`.
5. Both sides of a comparison are of one kind: numbers, decimals or texts for the ordering rows, and any one kind for "exactly" and "is not". Text is ordered character by character (R1).

**E7 Values.** A value is a term (E5), a name, or one of these.

| Value | Strict |
|---|---|
| `V as text` | `to_string(v)` |
| `the number of items in L`, `the number of characters in T` | `len(l)`, `len(t)` |
| `A plus B`, `A minus B`, `A times B`, `A divided by B`, `the remainder of A divided by B` | `a + b`, `a - b`, `a * b`, `a / b`, `a % b` |
| `the negative of V` | `-(v)` |
| `A followed by B` | `a + b`, for two texts |
| `the F of V` | `v.f` |
| `the item at position P in L`, then `(counting from 0)` or no note | `l[p]` |
| `the part of T from A to B (B is not included)` | `substring(t, a, b)` |
| `the number written in T` (an optional number) | `parse_int(t)` |
| `the number written in T, or Y if there is none`, only as the whole value of let or start, with or without a written kind; Y is worked out only when T holds no number | the number pattern of E14.7 |
| `a new K with F1 V1, F2 V2 and F3 V3`, or `a new K` for a record with no fields | `K { f1: v1, f2: v2, f3: v3 }`, `K {}` |
| `O`, or `O with V1 and V2` for an option that holds values | `K.O`, `K.O(v1, v2)` |
| `some V`, `no value` | `Some(v)`, `None` |
| `success with V`, `success`, `failure with V` | `Ok(v)`, `Ok(())`, `Err(v)` |
| `nothing` | `()` |
| `whether C` | the condition C as a value |
| `the result of P using V1, V2 and V3`, `the result of P`, with or without `(stopping on failure)` | `p(v1, v2, v3)`, or `p(v1, v2, v3)?` with the note |
| `the outcome of P using V1, V2 and V3`, `the outcome of P` | `p(v1, v2, v3)` |
| `the success of V` | `v?` |
| `a list of V1, V2 and V3`, `an empty list`, `an empty list of KINDS` | `[v1, v2, v3]`, `[]` |

1. A procedure P is one defined in the program, or a built-in function of the core said as its strict name with `_` read as a space: `the result of to lower using the name`, `the result of split using the line and ","`. A built-in's spoken name is not a name: E4.1 and E12.3 do not apply to it. Built-ins that take a handle are said only by E10. An argument for an `inout` or `sink` parameter gets its marker from the parameter (R5), and the arguments must match the parameters in number, or the reading is not valid (E11.1).
2. `the part of T from A to B` always has its note, and one that differs is `G0003`. Whole numbers divided take `(the remainder is dropped)` after B, or are `G0009`; on decimals it is `G0003`. `(counting from N)` with N not 0 is `G0003`.
3. `a list of V` holds one value, with "and" before the last of several. `an empty list of KINDS` writes the kind on the local it makes (`let n: List[T] = [];`); inside the value of a let or start that has no kind of its own, the local is given the whole kind of its value when every part of it is known (`some (an empty list of numbers)` gives `let n: Option[List[Int]] = Some([]);`, and `a list of (some (an empty list of numbers))` gives `let n: List[Option[List[Int]]] = [Some([])];`). Where the list's own kind reaches no name and no declared kind, as in `the number of items in` or `for each`, nothing keeps it, even inside a let or start (`Let the n be the number of items in (an empty list of numbers).` keeps the count's kind, not the list's, and so does `the number of items in (a list of (some (an empty list of numbers)))`), and it is `G0003`.

   When the core refuses a value because it cannot infer its kind (its `E0112`), it names one value: the value it reads with no kind wanted, such as the whole value of a let or start with no written kind or the list a count or a for each is given, or, in an is whose two sides together leave a part open, the left side. That `E0112` becomes `G0003` only when the value it names is the written empty list or still holds it, and otherwise stays `E0112`. A value holds the written list when it is built from it with `some`, `success with`, `failure with` and `a list of`, or takes it back out of one: `the item at position P in` out of `a list of`, and `the success of` out of `success with`. At a position written as a whole number, the item taken out holds it only when the item there does. At a position known only when the program runs, it holds it only when every item holds a written empty list of the same kind, and an item or a success taken out of it in turn holds it only when every item supplies one: each has an item at that position that holds it, or each is a success that holds it. This holds whichever part is open, the list's own kind or another part of the value holding it, such as the other side of an outcome: `Let the v be (failure with (a list of (an empty list of numbers) and (a list of 1))).` is `G0003`, though the list's kind is known; `Let the v (nothing or failure of list of numbers) be failure with (an empty list of numbers).` is accepted, its written kind closing the other side; `Let the v be (failure with (the item at position 0 in (an empty list of numbers))).` is `E0112`, since the item taken out no longer holds the list; and `If (failure with (an empty list of numbers)) is (failure with (a list of 1)), say "same".` is `G0003`, while the same is with its sides swapped is `E0112`.

   Without brackets, a list or a `whether C` is only the whole value of a statement's slot; anywhere else it is written in brackets (`some (a list of 1 and 2)`), or it is `G0003`.
4. **Grouping**, from loosest to tightest: "followed by"; "plus" and "minus"; "times" and "divided by"; "as text"; then terms, names and every other phrase of the table, the remainder included. These six are the operators; every other row of E7 and E10 is a phrase. Operators of one level group from the left, so "8 minus 3 minus 1" is (8 minus 3) minus 1. Round brackets group a value: `(8 minus 3) times 2`. Each slot of a phrase holds a term, a name, another phrase, or a value in brackets: `the age of the p as text` is `(the age of the p) as text`.

## Forms

**E8 Statements.** A statement is a sentence of its own, a step, or the part after the comma in "if", "Otherwise", "for each", counting, "while" and a case. "Depending on" is never the part after a comma (`G0007`). In the shapes, S is a statement, C a condition, V a value, N and I names, L a list, P a procedure, and PL a place: N, `the F of PL` or `the item at position Q in PL`.

| Form | Exact English | Strict |
|---|---|---|
| let | `Let N be V.`, `Let N (K) be V.` | `let n = v;`, `let n: T = v;` |
| start | `Start N at V.`, `Start N (K) at V.` | `var n = v;`, `var n: T = v;` |
| set | `Set PL to V.` | `pl = v;` |
| add | `Add V to PL.`, `Increase PL by V.`, where each position in PL is a term or a name (`G0003` otherwise) | `pl = pl + v;` for a number or decimal; `push(inout pl, v);` for a list, or `let add_K = v; push(inout pl, add_K);` when V names PL's local |
| for each | `For each I in L, S.` or `For each I in L:` with steps | `for i in l { s }` |
| counting | `For each I from A to B, S.` or with steps, with the note of E12.5 after B or none (any other note is `G0003`) | `var next_K = a; let last_K = b; var going_K = next_K <= last_K; while going_K { let i = next_K; s if next_K == last_K { going_K = false; } else { next_K = next_K + 1; } }` |
| while | `While C, S.` or `While C:` with steps | `while c { s }` |
| if | `If C, S.` or `If C:` with steps, then optionally `Otherwise, S2.` or `Otherwise:` with steps | `if c { s }`, `if c { s } else { s2 }`, and `else if` for a chain |
| depending on | `Depending on V:` with one case per step | `match v { … }` |
| call | `P using V1, V2 and V3.`, `P.` | `p(v1, v2, v3);`, or `p(v1, v2, v3)?;` (E14.5) |
| work out | `Work out V.` | `v;` |
| stop | `Stop.` | `return;`, or `return Ok(());` in a function that gives `nothing or failure of E` |
| give back | `Give back V.` | `return v;`, or `return Ok(v);` when V is of the success kind of a function that gives a result |
| do nothing | `Do nothing.` | an empty block |

A case is `if it is PAT, S.`, `if it is PAT:` with steps, or `Otherwise, S.` for `_`, at any position; cases are tried in order (R7). The patterns are: a term (`3 =>`, `"a" =>`, `true =>`); `O` and `O with B1 and B2` (`K.O`, `K.O(b1, b2)`); `some B`, `no value`, `success with B` and `failure with B` (`Some(b)`, `None`, `Ok(b)`, `Err(b)`). Each B is a new name, or `anything` for `_`.

1. Set or add on a local made by let, an item, a counter, a parameter that is not changed or taken (E9), a constant or an option is `E0200` (R4), found before mapping.
2. An "if" directly after the comma of another "if" is `G0002`: it could mean `If C and D, S.` or an "if" inside an "if". No meaning is chosen, and no reading is listed (E11.3): an "if" inside an "if" is not one sentence. An "if" that is the whole statement after the comma of an "Otherwise" is a chain: `If C, S. Otherwise, if D, S2. Otherwise, S3.`
3. **Where Otherwise belongs.** A sentence that starts with "Otherwise" belongs to the last sentence before it at its own level: for an unnumbered Otherwise, the last unnumbered sentence, a definition or a refused sentence included; for `N. Otherwise`, step `N.`. The steps that sentence owns come between them. That sentence must be an "if", or a chain ending in one, with no otherwise yet, in the Otherwise's own chapter: a heading ends an if, so an Otherwise after a heading belongs to no if. Anything else is `G0007`, whose message says that an Otherwise must follow an if that has no Otherwise yet, in the same chapter at the same step level. In a "depending on" list, a step with the next number that starts with "Otherwise" is a case instead.
4. `Give back failure with V.` fails, `Give back success with (failure with V).` gives back `Ok(Err(v))`, and `Give back (failure with V).` is `G0003`. "Give back" is only in a procedure with "giving", a procedure that propagates io errors (E14.5), or a program that gives back a kind (E9). "Stop" is only where the success kind is nothing: a procedure without "giving" or giving `nothing or failure of E`, and the program's statements when it gives back no kind or `nothing or failure of E`. "Do nothing" is only a whole body. Anything else is `G0007`.
5. A case needs every option of a choice, both true and false, both "some" and "no value", or both "success" and "failure", or else an Otherwise; a number or a text always needs an Otherwise (the core's `E0105`). A case's statement may not hold a semicolon.
6. **Two one-line forms** join parts with a semicolon outside quotes and brackets. `If C, S; otherwise, S2.` is the two sentences `If C, S.` and `Otherwise, S2.` `Depending on V: CASE; CASE; …` on one line, each case written as a step without its number, is `Depending on V:` with those cases as its steps. The say-back never writes them.

**E9 Definitions.** Each definition is made once in the program (`G0006`) and is never a step (`G0007`). K, K1 and K2 are kinds written as in E5.

| Form | Exact English | Strict |
|---|---|---|
| choices | `Each K is one of: O1, O2 or O3.`, with `O (K1 and K2)` for an option that holds values | `enum K { O1, O2(T1, T2), O3 }` |
| record | `Each K has: F1 (K1), F2 (K2) and F3 (K3).`, `Each K has no fields.` | `struct K { f1: T1, f2: T2, f3: T3 }`, `struct K {}` |
| constant | `The N is V.` | `let N = v;` |
| adjective | `Each K is W when C.` | `function is_w(it: T) -> Bool { return c; }` |
| procedure | `To P:`, `To P using N1 (K1) and N2 (K2):`, either ending `, giving K:` | `function p(n1: T1, n2: T2) -> T { s }` |
| program | `The program gives back K.` | `main`'s result type `T` |

1. A choice has one or more options, with "or" before the last. A constant's V is one literal term (anything else is `G0003`).
2. An adjective's W is one or more words without quotes, compared ignoring case and runs of spaces. Its words follow E4.1 (a reserved word is `G0003`, a number or limit word `G0004`), and W may not be `a digit` (`G0003`). "It" in C stands for the value, and C may use "it", constants, options and other adjectives (anything else is `G0005`).
3. A parameter's kind may be followed by `, changed` for an `inout` parameter or `, taken` for a `sink` parameter: `prices (list of numbers, changed)`. A procedure with "giving" gives back a value of kind K on every path (the core's `E0119`). Its steps may use its parameters, constants and options, and call any procedure, itself included.

**E10 Input and output.** A program reaches outside itself only through these sentences and values. The core's handles (R18) never appear in English: the mapping adds them (E14.4). Below, `out`, `err`, `in` and `fs` are the handles of type Stdout, Stderr, Stdin and Fs.

| Form | Exact English | Strict |
|---|---|---|
| say | `Say V.`, `Print V.`, `Show V.` | `print(out, v);` for text; `print(out, to_string(v));` for a whole number |
| say on standard error | `Say V on standard error.` | `print(err, …);` as for say |
| say without a line end | `Say V without a line end.`, `Say V on standard error without a line end.` | `write(out, …);`, `write(err, …);` |
| ask | `Ask "Q" and call the answer N.` | `print(out, "Q"); let n = answer_K(in)?;` |
| read a line | `Read a line and call it N.` | `let n = answer_K(in)?;` |
| read the rest | `Read the rest of the input and call it N.` | `let n = read_all(in)?;` |
| read a file | `Read the file T and call it N.` | `let n = read_file(fs, t)?;` |
| write a file | `Write V to the file T.` | `write_file(fs, t, v)?;` |
| rename a file | `Rename the file T to U.` | `rename_file(fs, t, u)?;` |
| values | `the next line of the input`, `the rest of the input` | `read_line(in)`, `read_all(in)` |
| | `the contents of the file T`, `the outcome of writing V to the file T` | `read_file(fs, t)`, `write_file(fs, t, v)` |
| | `the outcome of renaming the file T to U` | `rename_file(fs, t, u)` |
| | `the outcome of saying V`, with `on standard error` and `without a line end` as for say | `print(out, …)`, `print(err, …)`, `write(…)` |
| | `the arguments`, a list of texts, used only in the program's own statements (`G0007` elsewhere) | `main`'s `List[String]` parameter |

1. The io error kind is the core's `IoError`, with the options `missing`, `denied`, `binary` and `failed` (`NotFound`, `Denied`, `NotText`, `Failed`, which E14.2 maps them to), each holding the path as text, or "standard input".
2. Ask and read a line stop with `failure with failed with "standard input"` when no line is left. The sentences that read, write or rename a file, or read the rest, stop with the core's failure. Each needs a function that gives failure of io error (E14.5); elsewhere it is the core's `E0204`. A failure that reaches the end of the program writes `error: ` and the failure to standard error, with status 1 (R19). A success writes nothing more when it holds nothing, and otherwise writes its value as R19 says.
3. Say takes text or a whole number; anything else, such as a decimal, a list, true or an option, is the core's `E0100`. A value with no single kind, such as text plus a number, maps as text, so the core reports it.

## Reading

**E11 Reading and refusal.** Each sentence is read against every form in E8 to E10.
1. Every way of filling a form's slots is tried: every split of the sentence at the form's fixed words outside quotes and brackets, and every split of a condition at "and" and "or". A value is read both as a name and as each phrase of E7 that fits it, and these are separate readings; its operations group only as E7 says. A reading is valid when every slot holds a term of the shape that slot takes (E5, E7), every name in it exists there (E4), every call has as many arguments as its procedure has parameters, handles not counted, and every option as many values as it holds. Kinds are checked after the one meaning is found (E5).
2. A sentence with exactly one meaning is accepted. Readings that give the same strict code count as one meaning. `greater than N` (E6), `Increase PL by V.` (E8), `Print V.` and `Show V.` (E10) are **near forms**: each reads as the first form of its row, which the say-back writes. Where the same words also read as a call, or through a name or adjective of the program, that reading is kept and the near form's is not (E4.3): beside a procedure `show total`, `Show total.` is its call, whatever local is named total.
3. A sentence with two or more meanings is `G0002`. No reading is chosen. `G0002`'s message is only `this sentence has more than one meaning`, or `this case has more than one meaning` for a case. After it, the refusal lists each reading, one per line, in the reader's order: the sentence as E15.1 writes it, with round brackets added around each group joined by "and" or "or" that E12.4 brackets in that reading and the sentence does not already hold in brackets, and each comparison whose note contradicts its phrase (E6.2) said as E12.5 says that reading, its value written as in the sentence, so `more than 8 (8 is included)` reads as `more than 8 (8 is not included)` and as `at least 8 (8 is included)`. Each sentence so written is read again whole, every part of it, where the refused one stands. The readings are listed only when each so written has exactly that one meaning, no reading of the sentence or of one so written was dropped at the limit of readings, those read again take no more reading steps together than one sentence and each keeps the other limits of E15.3 alone, and each shows on standard error as written (E15.1). Otherwise none is, as for E8.2. So `If true and true or false, say 1.` lists `If (true and true) or false, say 1.`, then `If true and (true or false), say 1.`
4. The refusals of E6.4 and E8.2 apply to each reading: a reading that joins with both "and" and "or" outside brackets, or puts an "if" where E8.2 refuses one, counts as two meanings. For "and" and "or", they are the chain grouped from the left and grouped from the right, in that order.
5. A form **fits** a sentence when the sentence starts with the form's first fixed word and holds its other fixed words, in order, outside quotes and brackets; a call fits only when the sentence starts with a procedure's name, so a call to a procedure that does not exist is `G0001`. A sentence that no form fits is `G0001`, and the first shapes of the **nearest** forms are shown: the forms whose shape starts with the sentence's first word, in the order of the tables here; when there are none, let, if and say. A sentence that some form fits but no reading makes valid takes its code from the first form that fits, in the order of the tables; from that form's first split, taking each slot as short as possible from the left; and from that split's first slot that fails (`G0003`, `G0004` or `G0005`). A value slot whose text starts with a digit, a `-` or a double quote fails as a term (`G0003`); one that holds the fixed words of a phrase of E7 or E10 fails as that phrase (`G0003`); any other fails as a name (`G0003`, `G0004` or `G0005`, by E4.1).

## The say-back

**E12 Say-back.** The say-back is the inverse of the mapping (E14), made with no AI. Each list of strict statements, a function's body or a block, is said from its first statement to its last. At each statement, the runs of table A are tried first; if none applies, the statement is said alone by the first row of table B that its shape **and the types of its parts** select. Values are said by table C. The result must read back to the same tree under E13. For a strict input, E13.2 specifies when the command must refuse to print it.

**A. Runs.** These are tried in this order, and each run is said as one sentence:

| Run of strict statements | Said as |
|---|---|
| `print(out, T);` on standard output with T a text literal, then, in the same list, `let n = answer_K(in)?;` with no written kind, when the helper is not said (rule 1) | `Ask T and call the answer N.` |
| the counting of E8, when rule 1 allows it | `For each I from A to B (note), S.` |
| the number pattern of E14.7, when rule 1 allows it | `Let N be the number written in T, or Y if there is none.` (or `Start`), with `(K)` after N when written |
| `let add_K = v; push(inout pl, add_K);` where PL's positions are terms or names, V names PL's local, and rule 1 allows the pair | `Add V to PL.` |

**B. Statements.** The first row that applies:

| Strict statement, with the types that choose the row | Said as |
|---|---|
| `let n = answer_K(in)?;` with no written kind, when the helper is not said | `Read a line and call it N.` |
| `let n = read_all(in)?;`, `let n = read_file(fs, t)?;`, with no written kind | `Read the rest of the input and call it N.`, `Read the file T and call it N.` |
| `let n = v;`, `var n = v;`, with `: T` when written | `Let N be V.`, `Start N at V.`, with `(K)` after N when written |
| `pl = pl + v;` where PL is a number or decimal whose positions are terms or names | `Add V to PL.` |
| `pl = v;` | `Set PL to V.` |
| `push(inout pl, v);` where PL's positions are terms or names and V does not name PL's local | `Add V to PL.` |
| `print(out, v);` with v text, or `print(out, to_string(v));` with v a whole number; the same with `err` or `write` | `Say V.`, with `on standard error`, `without a line end`, or both |
| `write_file(fs, t, v)?;` | `Write V to the file T.` |
| `p(…);` where p gives no result; p a procedure that is not an adjective, or a built-in that no phrase of E6, E7 or E10 says | `P using ….` |
| `p(…);` where p gives a result, for the same p | `Work out the outcome of P using ….`, so a failure that is dropped is never said as a bare call |
| `v;` | `Work out V.` |
| `return;`; `return Ok(());` where the success kind is `Unit` | `Stop.`, except the last one of rule 6 |
| `return Err(v);` in a function that gives a result | `Give back failure with V.` |
| `return Ok(Err(v));` | `Give back success with (failure with V).` |
| `return Ok(v);` where v is of the success kind; `return v;` | `Give back V.` |
| `if c { s }`, with `else if` and `else` | `If C`, `Otherwise, if D`, `Otherwise`; an empty `else { }` is `Otherwise, do nothing.` |
| `for i in l { s }`; `while c { s }` | `For each I in L`; `While C` |
| `match v { … }` | `Depending on V:`, one case per arm in order; `_ =>` is `Otherwise` |
| an empty block; an empty `main` | `Do nothing.`; no sentence |

**C. Values.** The first row that applies; any other value is said by its own row of E6, E7 or E10.

| Strict value, with the types that choose the row | Said as |
|---|---|
| a negative literal (S1.6: `-` directly before the digits); any other `-v`, `- v` or `-(v)` | the literal; `the negative of V` |
| `a + b`: texts; numbers or decimals | `A followed by B`; `A plus B` |
| a comparison, `not`, `and`, `or`, `contains`, `starts_with`, `is_digit` or an adjective's `is_w` call: as the condition of an `if` or a `while`; anywhere else | the condition, by rule 5; `whether C`, whose parts are said as conditions with no further "whether" |
| `p(…)?`; `p(…)` where p gives a result; `p(…)` otherwise; p a procedure that is not an adjective, or a built-in that no phrase of E6, E7 or E10 says | `the result of P (stopping on failure)`; `the outcome of P`; `the result of P` |
| `v?` otherwise | `the success of V` |
| `to_string(v)` other than the whole argument of a say | `V as text` |
| `print(…)` or `write(…)` | `the outcome of saying V`, with the say's own additions |
| `IoError.NotFound`, `Denied`, `NotText`, `Failed` | `missing`, `denied`, `binary`, `failed` |
| `K.O`, `K.O(v1, v2)` | `O`, `O with V1 and V2`, with O as `'K.O'` when rule 3 quotes it |

1. **Patterns.** An adjective is a function of exactly the adjective's shape whose `T` is a kind of E5 (a handle is not) and whose condition E9.2 allows (a call is allowed only to another adjective or to a built-in that a phrase of E6 or E7 says), and whose words no local, parameter, option, constant or other procedure shares; any other `is_w` is said as a procedure under its quoted name. The helper is the function named `answer_K` whose body is exactly the helper of E14. It is not said when it has at least one call and every call is the whole value of `let n = answer_K(in)?;` with no written kind, each then said as a read a line or an ask; otherwise it is said as a procedure under its quoted name, and every call to it as a call. `main` called from any procedure, itself included, is said `'main'`.
   **Made-up names.** A counting, an add pair or a number pattern is said as one sentence only when (a) the names it hides (E14.6) are used nowhere in the function outside its own fixed parts: not in A, B, S, T, Y, V or PL, and not after it; (b) its K is the one E14.6 gives: the smallest number such that no name of its set is the mapped name of a name the say-back writes in the function, where handle parameters and `main`'s list of arguments are never written (E14.1, E14.4); and (c) no later construct of the same shape in the function has a smaller K. Then mapping its sentence gives the same K. Otherwise its statements are said one by one, with the made-up names quoted.
2. **Sentences.** Each statement and definition is said in the first shape of its row, each sentence on a line of its own. The body of an "if", an "Otherwise", a loop or a case is said inline, after a comma, when it is one sentence, counted after the runs of table A, that is not an "if", a loop or a "depending on"; otherwise it is said with steps, and "depending on" always is. An "Otherwise" is a sentence of its own, numbered like its "if" (E3.1); an empty else block is `Otherwise, do nothing.`, and a missing one is not said. A chain is said as `Otherwise, if`.
3. **Names.** A value name follows "the", except kinds, options, adjectives, procedures, items, counters, bound names, fields after "with" in a new record, and names in the head of a definition. A strict name is said in words when its words (split at `_`, or before each capital) are a name that E4 accepts, that maps back to it by E14.2, and that no other strict name in the program shares, kinds counted apart from the rest; a defined kind is also quoted when its plural is another kind's, or when its words or plural read as a kind of E5 (`optional number`). Otherwise it is said quoted, and an option, when quoted, always as `'K.O'`. If reading the sentence back by E11.1 still finds a second reading, every name in it is said quoted.
4. **Values.** Whole numbers in digits; decimals as digits, `.` and digits, the fewest that read back to the same Float, never in exponent form; text in its quotes, with the escapes of E5; kinds as E5 writes them. A local's kind is said exactly when the strict code writes one. A value or a place is said with the fewest brackets that read back to the same tree (E7.4): an operand in brackets when its operator binds more loosely than the one around it, or binds the same and is the right operand; a slot of an E7 phrase in brackets unless it holds a term, a name or `the arguments`; a list or a `whether C` by E7.3. A group of "and" inside "or", or of "or" inside "and", is always in brackets.
5. **Comparisons.** The first phrase of each row ("more than", "less than", "at least", "at most"); "is" and "is not" for equality, "are" and "are not" when the left side is a list, and "is exactly" for equality with true or false; a value of true or false used as a condition is `V is true`, and its `not` is `V is false`, or `(C) is false` for a condition C; the boundary note always follows the first four rows. Positions add `(counting from 0)`, whole-number division `(the remainder is dropped)`. A counting is said `For each I from A to B (both ends included and worked out once), S.`; when A and B are whole numbers written out and A is more than B, the note is `(nothing runs because A is more than B)`.
6. **Results.** A procedure that gives `T or failure of io error` and propagates io errors (E14.5) is said with `giving K` for T when T is not itself a result, or no "giving" for nothing; any other result kind is said whole, a result inside it in brackets: `giving (number or failure of text) or failure of io error`. `The program gives back K.` is said exactly when `main`'s result type differs from the one E14.5 gives `main` without that sentence: `Result[Unit, IoError]` when `main` propagates io errors, and none otherwise. A last `return Ok(());` is not said when the mapping would add it to the body without it.
7. **Order.** With the source map (E13.3), the program is said in its files, chapters and reading order, the main file first and the others by name, each titled chapter under its heading, and a run of table A is one sentence only when no heading or definition stands between its statements. Without it, it is said as one file with no headings: the items in strict order, with `main`'s statements in `main`'s place.

**E13 Round trip.**
1. For every accepted exact English program T: its say-back is accepted, maps to the same strict code as T, and says back to itself.
2. For a strict program X that the core accepts, `explain` prints its say-back only if the English checker accepts it and it maps back to X. Otherwise `explain` writes the reason to standard error, prints no program and exits with status 3. The reader's limits (E15.3) apply to the generated English. A strict sum with 257 additions in one value can pass `check`, run and build while its English exceeds the 256-operator limit (`G0010`). Two strict programs are the same when their syntax trees match, ignoring brackets, layout, the order of items, a written `-> Unit`, the name of `main`'s argument list, that list when it is never used, an `else` block whose only statement is an `if` (the same as `else if`), every handle parameter and the argument passed to it, and the names of the handles given to built-ins (their types still count).
3. **The source map.** The strict code holds all of the program's meaning. The source map, kept with the lock, holds what strict code cannot: the files, the chapter titles, and the file, chapter and sentence of each strict item and statement. For a translated program the lock keeps it; for exact English, elaboration builds it fresh from the `.pap` files on every `check`, `run`, `build` and `explain`. Each construct the mapping makes takes the place of the sentence it came from: its file, its chapter's title (none for an opening chapter with no title, which E15.1 names by its file), the sentence's number in that chapter, and the sentence's line and column. The helper `answer_K` takes the first sentence in reading order that asks, an added `return Ok(());` takes its procedure's head (for `main`, the last statement of the main file), and a handle parameter takes its procedure's head. A say-back made with the map keeps the person's files, chapters and order of definitions and statements, each said by E12, not their wording or line breaks; one made without it follows E12.7. The meaning of the two is the same. **Not built yet:** the map of a translated program, which comes with the lock.

## Mapping

**E14 Mapping to the core.** An accepted program becomes one strict file by these rules and no others.
1. The file holds the program's choices, then its records, constants, adjectives and procedures, then the helper `answer_K` when used, each in reading order, then `main`. `main` takes, in this order, `args_K: List[String]` when the program uses the arguments or a call to `'main'` passes a list, and `in_0: Stdin`, `out_0: Stdout`, `err_0: Stderr` and `fs_0: Fs` for the handles it uses, itself or through the procedures it calls. It holds the program's statements in reading order.
2. Locals, parameters, fields and procedures become lower names, their words joined by `_` (`word_count`), and adjective W becomes `is_w`. Kinds, options and constants become each word capitalised and joined (`ShirtSize`, `ExtraLarge`). A mapped name that is a keyword, a reserved word, `main`, a built-in function, or a built-in type or option gets `_` added (`match_`, `Result_`, `main_`); so does a constant whose mapped name is a kind's (`Color_` beside the choice `Color`), as E4.3 lets them share a name. The io error options map as E10.1 says. A quoted name maps to itself, and `'main'` names the program's own `main`.
3. Kinds: number `Int`, decimal `Float`, text `String`, true or false `Bool`, nothing `Unit`, io error `IoError`, `list of K` `List[T]`, `optional K` `Option[T]`, `K or failure of E` `Result[T, E]`, and a defined kind its mapped name.
4. **Handles.** A procedure that uses a handle, itself or through a procedure it calls, takes it as a parameter, before its other parameters and in the order of 1; every call passes it. A handle, and `main`'s list of arguments, is named as in 1 with the smallest K from 0 that no other name in the function uses (`out_1` when the function has a local `out_0`).
5. **Results.** A function gives failure E when its result type is `Result[T, E]`. A procedure whose head names no failure kind **propagates io errors** when its steps use a sentence of E10 that stops on failure, "the success of" a value that may fail with an io error, or a call statement or a noted "the result of" of a procedure that propagates ("the outcome of" one does not); the propagating procedures are the smallest set that satisfies this rule. It then gives `Result[T, IoError]`, with T from its "giving" or `Unit`. `main` does the same unless the program gives back a kind. Inside a function that gives failure E, a call statement of a procedure that gives failure E maps with `?`. "The result of" with `(stopping on failure)` maps with `?`; without it, of a procedure that can fail, it is `G0009`. "The outcome of" never does. A call statement of a procedure that gives a failure, anywhere else, would drop that failure unseen: it is `G0009`, and `Work out the outcome of P using ….` drops it on purpose. A function that gives `Result[Unit, E]` and can reach its end (R9) ends with `return Ok(());`.
6. **Made-up names** end in `_` and a number: `answer_K` with the helper's `line_K`, and the sets `next_K`, `last_K` and `going_K` for a counting, `add_K` for an add, and `number_K` and `found_K` for a number pattern. For `answer_K`, K is the smallest number from 0 that no name in the program uses. For the others, K is taken in reading order, afresh for each construct: the smallest number from 1 such that no name of the construct's set is the mapped name of a name written in the function, quoted names included, or was made for an earlier construct of the function. E12.1 says when the say-back uses these rows.
7. **The number pattern.** `Let N be the number written in T, or Y if there is none.` maps to `var number_K = 0; match parse_int(t) { Some(found_K) => { number_K = found_K; } None => { number_K = y; } } let n = number_K;`, with `var n` for start and `let n: T` when N's kind is written. Y runs only when T holds no number.

The helper, added only when used:
```
function answer_K(in_0: Stdin) -> Result[String, IoError] {
    match read_line(in_0)? {
        Some(line_K) => { return Ok(line_K); }
        None => { return Err(IoError.Failed("standard input")); }
    }
}
```

**E15 Diagnostics.**
1. A refusal gives its code, its rule as the code tables give it, its place and the sentence: `G0006 (E4) at chapter Prices, sentence 3 (main.pap:7:1): Say "b".` The sentence is written as in the file, on one line: each run of spaces outside a text, and each run of spaces and line ends holding a line end, is one space; a text's other spaces are kept. An opening chapter with no title is named by its file (`main.pap, sentence 2`), and a heading's place is `heading of chapter TITLE`. `G0001` adds the shapes of the nearest forms (E11.5), and `G0002` says that the sentence, or the case, has more than one meaning, then lists its readings (E11.3), which only the text report on standard error carries: `check --json` and the versioned format do not. On standard error, each field of a refusal (its heading, the file name in it included, its message, each shape, each reading and its fix) and each file name in an error is shown before the lines are joined, as a strict diagnostic's source line and file name are: a tab as it is, every other C0 control character and DEL as its Unicode control picture (`␇` for U+0007, `␡` for DEL), and any other control character, the line and paragraph separators U+2028 and U+2029, and every format character of the renderer's list as `�`, so a line end in a file name is `␊` and starts no line. That list is every format character (General_Category Cf) of Unicode 17.0.0 except the zero-width non-joiner U+200C and the zero-width joiner U+200D, which are shown as they are, since they join letters and emoji; a format character first assigned after Unicode 17.0.0 is shown as it is too; `check --json` and the versioned format (`spec/diagnostics-v1.md`) keep every field's characters as they are.
2. A core diagnostic in the mapped program, a `P` code included, is reported in the same way at the sentence that produced the construct, with its core code and rule, such as `E0105 (R7)`. The one exception to 1: its heading on standard error shows `E15` in their place, `E15 at main.pap, sentence 3 (main.pap:3:1): Add the number written in line to the total.`, while `check --json` and the versioned format keep them.
3. The reader works in stages: the text (E1, E2); where sentences and steps stand (E3), a colon on a sentence that may own no steps included (only a sentence that starts with if, Otherwise, for, while, depending or to may own steps); the definitions, placed (a procedure head that owns no steps is refused here), then read in passes (their kinds, then their shapes, their heads and their bodies); the statements, each sentence's names and forms, and a colon sentence among them that owns no steps; the kinds of the values (E5's `G0009`); how deep the code nests (S3); and last the core's diagnostics (2) in the mapped program, only when no stage before them refused anything. Each other stage reads only what the stages before it did not refuse. Every sentence is read within the reader's limits, which the Limits table of `spec/pappaya-v0.md` gives (100 round brackets open at once, 256 operators in one value, 1,000,000 reading steps), and a sentence that passes one gets one refusal at that sentence: nesting (`P0008`) before the operator count (`G0010`) before the reading work (`G0011`).

   The first refusal is the first in reading order of the earliest stage that refused anything: by file, then line, then column; `check`, `run` and `build` choose the same one. The other refusals follow in reading order, those of one sentence by column. A refusal about a condition is placed at the sentence that wrote it, so a problem in an `Otherwise, if` condition is at that sentence, not at the if it continues. A refused sentence defines nothing, and from the stage that refuses it on, the steps it owns are not read; a refusal an earlier stage found in them stays. Heads are read before bodies, so a definition named like an earlier one is `G0006` even when the earlier one's body would be refused. Definitions are read before the statements that use them, so a use of a name a refused sentence would have made is not reported, even one written above that sentence; nor is an Otherwise that would have belonged to a refused if.

   Reading stops at the program's 50th refusal, its files counted together whether it is one file or a folder, and one last line then says so: `reading stopped after 50 refusals`. The status stays 3. Each sentence a limit refuses (`P0008`, `G0010` or `G0011`) counts as one: the limits bound a sentence, the cap a program. Standard error shows the whole list, then that line when the cap stopped the reading; the versioned format gives each refusal as one object in this order, and `check --json` the first alone.
4. Each refusal's message says, in the words of exact English and never in strict code's (no `Int`, `var` or `?`), what is wrong: it quotes the words at fault, names kinds as E5 does, and tells the writer nothing to do, except that a refusal of an unknown name whose fix puts a near name in its place asks whether that name was meant. A core diagnostic's message is put into those words too. A sentence that works is shown only on a refusal's last line, `= fix: S`, where S is one sentence that, in the refused sentence's place, is read with no refusal, written on one line as 1 writes a sentence; the versioned format gives it as the refusal's fix.
5. A refusal names each file as it was supplied (`deep/er/main.pap`; a folder program's files by their names in the folder). An abort report, from `pappaya run` and from a built binary alike, names the program's main file by its own name, never the folders typed before it (`main.pap`), in its place and in `in the running program of main.pap`, so the two print the same bytes from any folder.

## A worked program

**E16** This program, the case `e16-worked-program`, is its own say-back with the source map (E13.3); without the map its say-back is the same with no heading (E12.7). It reads a file of scores, one name and score per line, and reports a grade for each line. It skips blank lines, so a file that ends with a line end reports nothing for the empty line after it.

```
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

## Refusal codes

A code has one rule in the registry even when several rules can trigger it. For example, E4.2 rejects a malformed quoted name with `G0003`, listed under E5. Look at the sentence and message for the specific cause. The English version of a word can matter. A call to a procedure named `show total` wins over the alternative spelling of `Say` in `Show total.` (E11.2).

| Code | Rule | Meaning |
| --- | --- | --- |
| G0001 | E11 | no form fits the sentence |
| G0002 | E11 | the sentence has two meanings |
| G0003 | E5 | a term or word is not valid in its slot |
| G0004 | E4 | a number or limit word inside a name or free words |
| G0005 | E4 | unknown name |
| G0006 | E4 | a name or definition given twice |
| G0007 | E3 | a sentence out of place |
| G0009 | E5 | a value of the wrong kind that the mapping would hide |
| G0010 | E15 | more operators in one value than the reader reads |
| G0011 | E15 | more reading steps for one sentence than the reader takes |
