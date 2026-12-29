# Pappaya specification, v0: the core chapter

## What this is

You can write a `.pap` file using [exact English](english-v0.md). The reader maps it to **strict Pappaya**, the language defined here. Whether the reader produces that program or you supply a strict source file (`.papx`), the checker checks it against the same rules.

Use **S** rules to read the syntax and **R** rules to understand what runs. Each conformance case cites a rule. For a quick check of a particular behavior, see the [limits](#limits), [diagnostic codes](#diagnostic-codes) and [known gaps](known-holes.md).

This chapter covers values, types, functions, control flow, errors and input and output.

Rules R12, R13 and R14 (audio, playout and barge-in, once effects) are reserved for the effects chapter.

Modules (R11), checked capabilities, `once`, `cancellable`, journals and replay are outside the current language. A program that receives `Fs` can reach every file the host account can reach (R18).

## Syntax

**S1 Lexical.** A strict source file is UTF-8 text. A leading byte order mark is an error here. English files follow E1 and E2 instead.

1. **Pappaya has no comments.** `//`, `/*` or `*/` outside a string is `P0009`; a file is described in its folder's README.md instead.
2. Whitespace (spaces, tabs, carriage returns and newlines) separates tokens and has no other meaning. A line ends at a newline, at a carriage return followed by a newline, or at a carriage return alone, as editors read a file. Any other space-like character, such as a no-break space or a byte order mark, is `P0003`.
3. **Names** are a letter or `_`, followed by letters, digits or `_` (ASCII only). A name that starts with an uppercase letter names a record, a choice, an option of a choice, or a constant. Every other name (variables, parameters, functions, fields) starts with a lowercase letter or `_`. A lone `_` is the catch-all and is not a name.
4. **Keywords:** `function struct enum let var return if else while for in match inout sink true false and or not`. A keyword used as a name is `P0004`.
5. **Reserved for the effects chapter:** `once` and `cancellable`. Either word in v0 core is `P0007`.
6. **Integers** are decimal digits. A `-` directly before the digits, with no space between, is part of the literal when the token before it is not a value (a name, a literal, `true`, `false`, `)`, `]` or `?`). The literal must lie in -9223372036854775808 to 9223372036854775807, or it is `P0006`.
7. **Floats** are digits, `.`, digits (`1.5`, `-0.25`). The same `-` rule applies. A literal stands for the Float nearest its decimal value, ties to even. A Float literal too large to be finite is `P0006`.
8. **Strings** are in double quotes. The escapes are `\n`, `\t`, `\"` and `\\`; any other escape is `P0003`. A string must close on the same line, or it is `P0002`; that includes a `\` at the end of the line.
9. **Punctuation:** `{ } ( ) [ ] , ; : . => -> ? = == != < <= > >= + - * / %`. Any other character is `P0003`.

**S2 Grammar.** There is one way to write each construct, with no macros and no overloading. A token that does not fit the grammar is `P0001`, reported at that token. A missing `;` is instead reported just after the previous token, with a fix that inserts it, when the next token can only start a statement (`let var return if while for match`) or, after a constant, an item (`struct enum function let var`).

```
file      = { item }
item      = struct | enum | function | const
struct    = "struct" Upper "{" [ field { "," field } [","] ] "}"
field     = lower ":" type
enum      = "enum" Upper "{" option { "," option } [","] "}"
option    = Upper [ "(" type { "," type } ")" ]
function  = "function" lower "(" [ param { "," param } ] ")" [ "->" type ] block
param     = [ "inout" | "sink" ] lower ":" type
const     = "let" Upper "=" literal ";"
type      = Upper [ "[" type { "," type } "]" ]

block     = "{" { stmt } "}"
stmt      = ("let" | "var") lower [ ":" type ] "=" expr ";"
          | place "=" expr ";"
          | "return" [ expr ] ";"
          | "if" expr block { "else" "if" expr block } [ "else" block ]
          | "while" expr block
          | "for" lower "in" expr block
          | "match" expr "{" { pattern "=>" block } "}"
          | expr ";"
place     = lower { "." lower | "[" expr "]" }

pattern   = "_" | literal
          | Upper "." Upper [ "(" bind { "," bind } ")" ]
          | ("Some" | "Ok" | "Err") "(" bind ")" | "None"
bind      = lower | "_"

expr      = or
or        = and { "or" and }
and       = not { "and" not }
not       = "not" not | cmp
cmp       = sum [ ("==" | "!=" | "<" | "<=" | ">" | ">=") sum ]
sum       = term { ("+" | "-") term }
term      = unary { ("*" | "/" | "%") unary }
unary     = "-" unary | postfix
postfix   = primary { "." lower | "[" expr "]" | "?" }
primary   = literal | "(" ")" | lower | Upper
          | lower "(" [ arg { "," arg } ] ")"
          | Upper "{" [ lower ":" expr { "," lower ":" expr } [","] ] "}"
          | Upper "." Upper [ "(" expr { "," expr } ")" ]
          | ("Some" | "Ok" | "Err") "(" expr ")" | "None"
          | "[" [ expr { "," expr } [","] ] "]"
          | "(" expr ")"
arg       = [ "inout" | "sink" ] expr
literal   = Int | Float | String | "true" | "false"
```

Notes on the grammar:
- Comparisons do not chain: `a < b < c` is `P0001`.
- An option with no values is written without parentheses: `Reply.Silent`, never `Reply.Silent()`.
- Patterns are one level deep. To look inside a carried value, match on it again inside the case. `Some(Ok(x))` is `P0001`.
- `Upper {` starts a record literal only when the next tokens are `lower :` or `}`, and never directly in the expression after `if`, `while`, `in` or `match`. So `if x < LIMIT { }` is a condition followed by an empty block. Inside brackets a record literal is allowed again: `if (P { }) == p { }`.
- `place "=" expr` is told apart from an expression statement by the `=` token. A place starts with a lower name, so `(x) = 1;` is `P0001`, reported at the `=`.
- Only lower names are called: `P(1)` is `P0001`. A constant's value is a literal without parentheses: `let K = (1);` is `P0001`.
- The first syntax error in the file, in reading order, is the one reported.

**S3 Nesting.** Code may nest at most 100 levels deep, or it is `P0008`. The Limits table gives this limit with every other one.
- Brackets: at most 100 `(`, `[` and `{` may be open at once. The bracket that goes over is reported.
- Syntax: a function body is level 1, and every statement, block and expression inside another adds one level, so in `return a + b + c;` the statement is level 2 and `a` is level 4, and a chain of 98 `+` in a `return` is too deep. A constant's value is level 1. The first node, in reading order, at level 101 is reported once its item has been read.

## Meaning

**R1 Types.** The basic types are:
- `Int`: a 64-bit signed integer. Any overflow aborts the program with `R0001`. That includes `-` applied to the smallest Int, `abs` of it, and dividing it by `-1`.
- `Float`: 64-bit IEEE 754, under the rules of R15.
- `Bool`, `String`, and `Unit`, whose one value is written `()`.

The other types are:
- **records** (`struct`): named fields, in declared order;
- **choices** (`enum`): options, each carrying zero or more values;
- `List[T]`;
- `Option[T]`, with the options `Some(T)` and `None`;
- `Result[T, E]`, with the options `Ok(T)` and `Err(E)`;
- the handle types `Stdin`, `Stdout`, `Stderr` and `Fs` (R18).

The checker rejects these:
- an unknown type (`E0106`);
- a value of the wrong type (`E0100`);
- a call with the wrong number of arguments (`E0103`);
- an unknown field (`E0104`);
- a record literal whose fields are not exactly the record's fields (`E0110`);
- indexing anything but a List with an Int (`E0116`).

Arithmetic (`+ - * /`) takes two Ints or two Floats; `%` takes two Ints; `+` also joins two Strings. There is no implicit conversion. `==` and `!=` compare two values of the same type, structurally, and compare Floats as R15 says. `< <= > >=` compare two Ints, two Floats or two Strings; Strings compare character by character.

**R2 Values, not references.** An assignment, a read, a default or `sink` argument and a return each copy the value: changing a copy never changes the original, however deeply the value is nested. An `inout` argument (R5) is not a copy: it is the caller's own place, which no other argument may name (R6). Its value is moved into the call, and the place gets the final value back when the call returns, including through `?`. A handle (R18) is never copied: the name of a handle parameter may only be passed on as an argument, and the function called then reaches the same resource, so what it writes the caller sees. There are no pointers, no references stored in values, and no null.

**R3 Names and inference.** Function signatures are written out in full. The types of local variables are inferred from their initial value, which is checked against the expected type when one is known: a declared type, a parameter type or the function's result type. A value whose type cannot be inferred needs a written type (`E0112`): `var out: List[Int] = [];` and `var x: Option[Int] = None;`.

Inference also works between values: `==` and `!=` take their type from either operand, whichever is written first (`[None] == [Some(1)]` and `[Some(1)] == [None]` both check), and a part left open inside `Some`, `Ok` or `Err` in a list item is filled by a later item (`[Some(None), Some(Some(1))]` is a `List[Option[Option[Int]]]`). Operands and list items are checked in the order they are written without seeing one another, and their types are then merged, so reordering operands that have no effect never changes whether a program checks.

A value whose type already failed, or that was rejected, adds no `E0112`, and no `E0100` unless the values that did not fail still conflict, as in `nope + true`. A rejected call, record literal or choice option is such a value, and so is what is given to one: `Ok(f(true))` with `f(n: Int) -> Int` is the one `E0100` that `f(true)` is, and `nope([])` is `E0102` alone. A value `return`ed from a function with no result type is one `E0100` (R9), so `return [];` there is not also `E0112`.

When neither operand of `==` or `!=` gives the type, as in `None == None` or `Ok(1) == Ok(1)`, it is `E0112` at the left operand. A part still open where no type will come and that no earlier error explains is `E0112` there: a local with no written type, the value `for` walks or `match` matches, the value before `.field`, the argument of `len`, the list given to `get` when nothing is expected of the result, an operator whose operands are still open where its type must settle, and an `==` or `!=` whose operands stay open once their known parts are accepted (`Ok(-[][0]) == Ok(true)` is `E0100`, since `-` cannot give a `Bool`).

A value with nowhere to go adds no `E0112` for its own type: the result of an expression statement, a value returned from a function with no result type, and the target of `=`. Dropping a result defers only the inference of that result; the operations inside it still need their operands' types, so `[];` checks while `None == None;` and `len([]);` are `E0112`.

A value given to something already rejected adds no `E0112` at any depth, since that rejection explains it: `C.B(None == None)` is `E0109` alone. A call refused for a missing marker (`E0202`), a wrong marker (`E0207`), an `inout` argument that is not a mutable place (`E0206`), exclusive access (`E0201`) or an index (`E0116`) is rejected too, and so is a variable used after it was given away with `sink` (`E0203`), so after `take(sink x)`, `let z = x; let s: String = z;` is `E0203` alone; the arguments of a call refused this way are read as given to something already rejected, so `Ok(abs(sink 1))` is `E0207` alone, and with `g(inout a: Int, b: Int) -> Int`, `g(n, 1) == true` is `E0202` alone and `g(inout 1, 1) == true` `E0206` alone. Ordering a List, an Option or a Result is `E0100` (R1) even while a part of it is open, so `[] < []` is `E0100`.

A part still open where a type is known takes that type: an arithmetic operator passes the type it is expected to give, an `Int`, `Float` or `String`, to its operands, and `-` an `Int` or `Float`, and an index expected to give `T` reads a `List[T]`, so `let n: Int = Err("a")? + Err("b")?;`, `let n: Int = (Err("e")?)[0];` and `1 == -Err("e")?` check, and `?` still needs a function that returns a Result (R10), whatever its operand.

An unknown variable or constant is `E0101`; an unknown function is `E0102`.

**R4 Immutability.** A local declared with `let` can never be reassigned or changed in place. Neither can a parameter without a mode word. Use `var` for a value that changes. Assigning to an immutable value is `E0200`, and when the value is a `let` local the fix replaces `let` with `var`.

**R5 Parameter modes.** Each parameter has a mode.
- **Default (no word):** read-only.
- **`inout`:** the function may change the caller's variable, and the change is visible to the caller when the function returns. The caller marks the argument `inout`. The argument must be a mutable place: a `var` local, an `inout` or `sink` parameter, or a field or list item of one. Otherwise it is `E0206`.
- **`sink`:** the function takes the value over, and inside the function the parameter is mutable. The caller marks the argument `sink`. If the argument is a variable, the caller may not use that variable again until it is assigned a new value (`E0203`). A variable sunk inside a loop body must be assigned again before the end of that body, unless that body always returns. A `while` condition runs again after each pass, so a variable sunk there must be assigned again in the body, and is given away after the loop.
- After an `if` or a `match`, a variable is given away if it is given away on any branch that does not always return. An `else if` condition runs only after the conditions before it, so what it gives away counts for its own branch and those after it. The right side of `and` and `or` may run, so what it gives away counts.
- An argument behaves as its parameter's mode says, even when its marker is missing or wrong: an unmarked argument to a `sink` parameter is still given away.

A missing marker on an `inout` or `sink` parameter is `E0202`, and the fix inserts the marker when the result would be valid: a `sink` marker always, an `inout` marker only before a mutable place. A marker that does not match the parameter's mode is `E0207`.

**R6 Exclusive access.** A variable passed `inout` may not appear anywhere else in the same call, in any argument or in the indexes of its own place (`bump(inout xs[xs[0]])` is `E0201`). It also may not be assigned in the statement that passes it, whether the call is in the value or in the target's indexes (`a = f(inout a);` and `xs[f(inout xs)] = 1;` are `E0201`).

**R7 Match.** A `match` must cover every option of a choice, both `true` and `false`, both `Some` and `None`, or both `Ok` and `Err`. Otherwise it needs a catch-all `_` case (`E0105`). A match on an Int or a String always needs `_`.
- Each case binds the values its option carries, one name or `_` per value. A wrong count is `E0109`.
- A pattern must fit the matched value's type (`E0118`), and options must exist (`E0108`).
- Cases are tried in order, and the first that fits runs.

**R8 Statements.** `if`, `while`, `for` and `match` are statements, not expressions. Produce values with `return` or by assigning a `var`. A condition must be a Bool (`E0111`).
- `for x in list` evaluates the list once, copies it, and binds `x`, immutable, to each item in order. Its expression must be a List (`E0115`).
- There is no `break` and no `continue`.
- Expressions run left to right: operands, arguments, list items and record fields in the order written. `and` runs its right side only when the left is `true`, and `or` only when the left is `false`.
- An assignment first works out its target place, including its indexes and whether they are in range, and only then its value. So `xs[9] = f()?;` aborts with `R0002` before `f` runs. The indexes of a place, in an assignment or an `inout` argument, run left to right, and an index that can abort or has an effect runs only after every index before it is checked: with `xs = [[0]]`, `xs[1][1 / 0] = 2;` aborts with `R0002`, not `R0003`, and `xs[1][0] = 2;` with `R0002`.

**R9 Returns.** A function that declares a result type must return a value on every path (`E0119`).
- A path returns if it ends in `return`, in an `if` with an `else` whose every branch returns, or in a `match` whose every case returns. Loops never count.
- A function without a result type returns `Unit`. It may use `return;` or simply end. Writing `-> Unit` means the same as leaving it out.
- `return expr;` in a Unit function, or `return;` in a function with a result type, is `E0100`.

**R10 Errors.** Failure is a `Result` value. The try operator `?` applied to a `Result[T, E]` gives the `T` inside `Ok`, or returns the `Err` from the enclosing function at once. It is allowed only on a Result, in a function that returns `Result[U, E]` with the same `E`. Otherwise it is `E0204`, and the code must match on the Result and convert the error.

**R11 Top level.** The top level of a file may only define records, choices, functions and constants. There is no global mutable state.
- A top-level `var`, or a constant whose value is not a single literal, is `E0401`.
- Two definitions with one name are `E0113`. That covers two items, two fields of one record, two options of one choice, two parameters of one function, or an item named like a built-in.
- A local variable may not reuse the name of a parameter or of another local in scope, which is also `E0113`.
- **New built-in names.** The built-in functions listed under "Built-in functions", the built-in types, the handle types (R18), `IoError`, `None`, `Some`, `Ok` and `Err` are reserved, so an item named like one is `E0113`: a program that defines `function len()` is refused. A built-in function added to the language after that list is not reserved in the edition that adds it, so it never breaks or changes a program that worked before it. A program's own item with that name wins everywhere in the program, and a program that defines no item with that name gets the built-in. A later built-in can become reserved only in a later edition, with a migration a program opts into.
- The tests show this with `twice(n: Int) -> Int`, a built-in that gives `n * 2` and exists only while a test build adds it; a normal build of Pappaya cannot add one. It joins the one lookup the built-ins above are found in, marked callable and not reserved, so strict code and English both reach it. A program that defines `function twice(n: Int) -> Int` returning `n + 1` and prints `twice(3)` prints `4`, with that built-in or without it. With it, a program that defines no `twice` and prints `twice(3)` prints `6`; as Pappaya ships, that program is `E0102`. The conformance cases are `conformance/r11-top-level/builtin-name` (`E0113`), `own-function-named-like-a-later-built-in` (prints `4`) and `later-built-in-used` (`E0102` as shipped). `crates/pappaya-cli/tests/new_names.rs` runs `later-built-in-used` through the conformance runner with the test-only built-in against a second expectation, that it prints `6`, and runs every accepted program in the repository with and without the test-only built-in, requiring the same strict code, say-back and output, byte for byte.
- **Reserved for modules: names across modules.** Pappaya has no modules yet; this rule fixes how they will name one another's items, so that adding them changes no accepted program. A module is a folder of `.pap` files, named by its folder's name, and a file uses one with a use sentence such as `Use the module "text".`, which names its folder. Each module has its own items, so two modules may each define `format`, and E4.3's one name space for options, constants, adjectives and procedures is each module's own. Another module's item is named by that module's name, `::` and the item's name, wherever the item's own name may stand: `text::format(1)`, `text::Size.Small`, `text::Page {}`. `::` follows only a module's name, so a qualified name is never read as a field or option access: `text.format` stays a field and `Size.Small` an option, whatever a local or a module is named. This is a naming model, not strict syntax: the strict parser refuses `::` (`P0001`, S2) now and after modules land, since modules are written in English and the reader maps a program and the modules it uses to one flat strict program, in which each module item has one strict name made from its module's path and its own name by a fixed rule that comes with modules. An unqualified item name means the module's own item, else the item of the one imported module that defines it, else a built-in, so a built-in added later never changes a name that the module or a module it imports defines. Which item an unqualified name means is decided when the name is looked up, before arguments are counted or kinds checked: a name that two imported modules define and the module itself does not is `E0114` at its unqualified use, even when only one of them could take its arguments, so E11.1 never drops a reading first. That code is kept for this rule and joins the code table with modules. In English the use is a sentence, and the refusal is reported there, when the sentence's names are read (E15.3), as E15.2 reports a core diagnostic. The say-back says a qualified name quoted with its module, `'text::format'` and `'text::Size.Small'`, as it quotes an option with its kind (E4.2, E12.3), and the quoted name reads back to the same item of the flat program; a form in words may come later, under E4.3's rule for new phrases. Today a qualified name is `P0001` (S2), and a use sentence, or a sentence that holds a quoted qualified name, is refused with a `G` code, since no form fits a use sentence (E11.5) and a quoted name is one strict name (E4.2); so no accepted program holds any of them.
- Five cases show this rule; each becomes a case of `spec/english-conformance/` when modules land. Each is a case folder holding `main.pap` and, beside it, the module folders it uses. Accepted, `spec/english-conformance/e4-module-items-named-by-module`: the folder `text` holds `To format using n (number), giving text:` with the step `1. Give back "#" followed by the n as text.`, the folder `money` holds a procedure of the same head with the step `1. Give back "$" followed by the n as text.`, and `main.pap` is `Use the module "text".`, `Use the module "money".`, `Say the result of 'text::format' using 1.` and `Say the result of 'money::format' using 2.`, which prints `#1` and then `$2`. Refused, `spec/english-conformance/e4-unqualified-name-from-two-modules`: the same folders `text` and `money`, and a `main.pap` of `Use the module "text".`, `Use the module "money".` and `Say the result of format using 1.`, which is `E0114` at that sentence. Refused at lookup, `spec/english-conformance/e4-unqualified-name-from-two-modules-of-different-arity`: the same, except that `money` holds `To format using n (number) and places (number), giving text:` with the same step, so only `text`'s procedure takes one number; the `main.pap` of `Use the module "text".`, `Use the module "money".` and `Say the result of format using 1.` is still `E0114` at that sentence. Said back, `spec/english-conformance/e12-module-items-said-with-their-module`: the accepted case says back as `Use the module "text".`, `Use the module "money".`, `Say the result of 'text::format' using 1.` and `Say the result of 'money::format' using 2.` in `main.pap`, then `text`'s procedure and then `money`'s, each `To format using n (number), giving text:` with its step as written there; that say-back is accepted, maps to the same flat strict program as the accepted case, tree for tree as E13.2 compares them, and says back to itself (E13.1). A later built-in, `spec/english-conformance/e4-module-item-named-like-a-later-built-in`: the folder `numbers` holds `To 'twice' using n (number), giving number:` with the step `1. Give back the n plus 1.` and `To bumped using n (number), giving number:` with the step `1. Give back the result of 'twice' using n.`, and `main.pap` is `Use the module "numbers".`, `Say the result of 'numbers::twice' using 3.`, `Say the result of 'twice' using 3.` and `Say the result of 'numbers::bumped' using 3.`, which prints `4` three times with the test-only built-in `twice` or without it: inside `numbers` its own `twice` wins, and in `main.pap` the one imported module's does. `crates/pappaya-cli/tests/module_names.rs` fails if this rule or a case leaves this text, and shows that today's parser refuses each qualified name here with `P0001`, that today's reader refuses each use sentence and each quoted qualified name with a `G` code, and that each module's procedures, held in one file with unqualified calls, run as the cases say and, for the accepted case, say back as written.

**R15 Numbers and text.**
- Integer division rounds toward zero, and the remainder has the sign of the dividend. Dividing by zero, or taking a remainder by zero, aborts with `R0003`.
- **Floats** follow IEEE 754 binary64 and never abort. Each operation rounds its exact result to the nearest Float, ties to even. No operation is fused or contracted unless the program writes the fused operation itself, so `0.1 * 10.0 - 1.0` rounds the product and then the difference. Subnormals are kept, never flushed to zero. `-0.0` is kept and prints `-0.0`. Every NaN prints `NaN`; its sign and payload are never observable. `==` on Floats is IEEE equality at any depth, so `NaN == NaN` is false and `0.0 == -0.0` is true, inside a List, record, choice, Option or Result too, and `!=` is its negation. Every ordering (`<`, `<=`, `>`, `>=`) with a NaN is false. Storing, copying or passing a Float keeps its bits. The Float table and the paragraph above it give every operation that takes or gives a Float.
- Strings are sequences of characters (Unicode scalar values). Lengths and positions count characters, not bytes.
- Indexing a list, or taking a `substring`, outside its bounds aborts with `R0002`.

**R16 Diagnostics.** `pappaya check --json` reports problems as JSON; `spec/diagnostics-v1.md` gives that document and the versioned format.
- **Codes:** `P` is a syntax error (the first one stops the parse), `E` is a checker error, and `R` is a run-time abort.
- **Stability:** a code never changes meaning.
- **Rules:** a diagnostic's rule is a registry id, read in its own chapter (`core` for S and R, `english` for E, `effects` reserved), shown bare in text and in that document (`R4`) and canonical in the versioned diagnostic format (`core:R4`).
- **Order:** the checker reports every error it finds, in source order.
- **Lines and columns** start at 1 and count characters; lines end as S1 says, so a lone carriage return starts a new line.
- **Fixes:** `fix` is present only when the edits can be applied mechanically.

**R17 Program entry and printing.** A program runs its `function main`, which takes no parameters or only the parameters the host gives (R18), and may declare any result type. A program with no `main`, or a `main` with any other parameter, is `E0121`.

A value prints in this canonical form:
- an Int in decimal;
- a Float with the fewest significant digits that read back to the same value, and of those the one nearest its exact value, or the one farther from zero when two are equally near (twice the smallest subnormal prints `1e-323`, not `8e-324` or `9e-324`, and 1125899906842624.25 prints `1125899906842624.3`): written out with a `.` when it is zero (`0.0`, `-0.0`) or its size is from 0.0001 up to but not including 10^16 (`1.0`, `1000.0`, `0.0001`, `0.30000000000000004`), and in exponent form otherwise (`1e16`, `1e-5`, `1.5e100`), or as `inf`, `-inf`, or `NaN` for every NaN;
- `true` or `false`;
- a String in double quotes, with newline, tab, `"` and `\` escaped as `\n`, `\t`, `\"` and `\\`;
- Unit as `()`;
- a List as `[1, 2]`;
- a record as `Item { name: "a", count: 1 }`, fields in declared order, and a record with no fields as `Empty {}`;
- a choice option as `Reply.Spoken("hi")` or `Reply.Silent`;
- `Some(3)`, `None`, `Ok(1)` and `Err(...)`.

A chain of calls deeper than 10,000 aborts with `R0004`. `main` is the first call, and a call to a built-in function counts like any other. The Limits table gives this limit in every mode.

**R18 Handles.** A handle lets a program reach outside itself. The handle types are `Stdin` (standard input), `Stdout` (standard output), `Stderr` (standard error) and `Fs` (the file system).
- Only the host makes handles, and gives them to the program's entry point, which in v0 is only `main`. `main` asks for them by type: each parameter is a handle type or `List[String]`, which receives the command-line arguments that follow the program (any other type is `E0121`). Each may appear at most once (`E0124`); order and names are free: `function main(args: List[String], out: Stdout, fs: Fs)`.
- A handle is an identity, not a copy: passing one passes the same resource, so a line a callee reads is gone for its caller too. A handle type may be written only as the type of a function parameter, and a handle may be used only as a call argument, written as the name of a handle parameter. Storing, returning, comparing or copying one, or giving an expression that is not a name where a handle is expected, is `E0122`; a name of another type there is `E0100` (R1). So a function reaches outside the program only through handles passed down to it from `main`.
- A handle parameter, and `main`'s `List[String]` parameter, take no mode word (`E0123`): what `inout` and `sink` mean for a handle is left to the effects chapter. Any other parameter of `main` is `E0121`, with or without a mode word.
- The built-in functions that take a handle do the reading and writing. Writing to `Stdout` or `Stderr` never returns an error: if the operating system refuses the write (the stream is open only for reading, or its reader has gone, as in `| head`), the program aborts with `R0005` and status 2. `Stdout` text held until a later handle operation and not delivered then is `R0005` at its print, never an `IoError` of that operation (R19's table). If a standard stream was closed at startup, reads see end of input and writes are discarded. An open stream can still refuse an operation.
- Reading standard input and reading, writing or renaming files never abort. Each failure is an `Err` of the built-in choice `enum IoError { NotFound(String), Denied(String), NotText(String), Failed(String) }`: no such file, permission denied, bytes that are not UTF-8, or any other failure, including a read from a descriptor that was open at startup but permits only writing. Each carries the path as the program wrote it, or `"standard input"`.
- A path goes to the host's file system as written, relative to the directory the program runs in; that file system decides what `.`, `..`, a trailing `/` and an absolute path mean, and an empty path names no file (`NotFound`). In v0, `Fs` reaches every file the host may reach; narrowing it, and handles for entry points other than `main`, wait for the effects chapter. An argument that is not UTF-8 has each bad sequence replaced by U+FFFD.
- The handle type names and `IoError` are built-in names: redefining one is `E0113`.

**R19 Exit status.** When `main` returns, the host finishes the program, after everything it wrote. These final writes are the host's own: `main` needs no handle for them.
- `Err(e)` writes `error: `, then `e` (a String as it is, any other value in canonical form), then a newline, to standard error, and exits with status 1.
- Unit and `Ok` of Unit write nothing. Any other `Ok(v)` writes `v`, and any other value writes itself, in canonical form and a newline, to standard output. Each exits with status 0.
- An abort exits with status 2, and the host reports it on standard error. If the value cannot be written, that abort is `R0005`. The report names the program by its file's own name, never the folders typed before it, in `pappaya run` and in a built binary alike, so the two print the same bytes from any folder: `deep/er/abort.papx` dividing by zero on line 3 reports `abort.papx:3:12: R0003 (R15) division by zero`.
- A program that does not check never runs: `pappaya check` and `pappaya run` write its diagnostics, each naming the file as it was supplied, to standard error (`check --json` writes its R16 document to standard output instead) and exit with status 3.
- **When output is seen.** `Stdout` text may be held and delivered later only as this table allows. On Unix both engines buffer standard output off a terminal and deliver each terminal write at once. Each case is in `conformance/r18-handles` (`h/`) or `conformance/r19-exit` (`x/`); `crates/pappaya-cli/tests/visibility.rs` runs each in both engines, as its README says.

| When | Rule | Cases |
|---|---|---|
| print or write to `Stdout` | may be held | `h/held-output-keeps-its-order` |
| `Stdout` is a terminal | each line is delivered at its newline | `h/lines-on-a-terminal` |
| any other handle operation: a `Stdin` read, a `Stderr` write, a file read or write | held `Stdout` bytes are delivered first | `h/prompt-before-input`, `h/output-before-error-stream`, `h/output-before-file` |
| an abort (`R0001` to `R0005`) | held bytes are delivered, then the abort report | `x/output-before-abort` |
| `main` returns | held bytes are delivered, then the value or `error:` line | `x/output-before-value`, `x/output-before-error-line` |
| delivering held bytes fails | `R0005`, status 2, at the earliest print whose bytes were not delivered; only computation can run between it and the failure, since every other handle operation delivers first | `h/undelivered-output-at-first-write`, `h/undelivered-output-after-delivered-output` |
| delivery fails while another abort is reported | the write came first in program order, so `R0005` wins | `h/undelivered-output-before-overflow` |
| Pappaya cannot write the abort report itself | the program's status 2 stands | `x/abort-report-cannot-be-written` |
| `Stdout` not open at start | written text is discarded (R18) | `h/output-not-open` |

## What a checked program does

A program that `pappaya check` accepts, run by `pappaya run`, has three outcomes in the language: it returns from `main` and finishes as R19 says, with status 0, or status 1 for an `Err`; it aborts with a run-time code, `R0001` to `R0005`, and status 2, where the call-depth limit is `R0004` (R17) and a result or output that cannot be written is `R0005`; or it runs forever, since `pappaya run` has no step limit. These are the outcomes the program itself decides: the host can still keep a run waiting inside a host call, such as a read from standard input, or end it from outside, as the signal for a file-size limit does. It never meets a value of the wrong type: the interpreter would report one as an internal error, and the conformance suite, `crates/pappaya-cli/tests/fuzz.rs` and the tests named below fail if a checked program they run meets one. A handle is never stored, returned, compared or copied (R18, `E0122`), so a handle never leaves the calls made from `main`. Each accepted program that `crates/pappaya-cli/tests/native.rs` builds with `pappaya build` and runs both ways, the checked conformance programs among them, gives the same output, files and status as a native binary; no wider native claim is made here. The interpreter's budgeted mode, a tool for tests and fuzzing rather than part of the language, sets no process status, and it ends whenever every host call it makes returns: it gives its caller `main`'s value, `Stopped::Halt` with the abort, or `Stopped::OutOfSteps` when its steps are spent or a value is too large for them. The Limits table gives the endings the system decides, and this section claims only what it says today: a host failure exits with status 71, never with an `R` code, and no mode gives it yet; an allocation the system refuses is, under `run`, a host failure for the reservations a program's values make while any other allocation ends the process as in native, not yet enforced, in the budgeted mode a host failure returned to the calling test, not yet enforced, and in a native program an end by Rust's allocator with its abort signal and no status from the host, enforced. Any other ending is a fault in Pappaya, not in the program. The tests are in `crates/pappaya-cli/tests/safety.rs`.

## Built-in functions

`T` stands for any type, and the same letter means the same type within one line. These names are reserved and cannot be redefined; a built-in function added after this list is not reserved (R11).

- `len(x: String or List[T]) -> Int`: the number of characters of a String, or of items of a List
- `chars(x: String) -> List[String]`: the characters of a String, each as a one-character String
- `split_words(x: String) -> List[String]`: the words of a String, split on runs of whitespace; a String with no words gives `[]`
- `split(x: String, sep: String) -> List[String]`: split on a separator; an empty separator splits into characters. Splitting the empty String gives `[""]` with a separator and `[]` with an empty one
- `join(x: List[String], sep: String) -> String`: join Strings with a separator
- `contains(x: String, y: String) -> Bool`: whether the first String contains the second
- `starts_with(x: String, y: String) -> Bool`: whether the first String starts with the second
- `substring(x: String, start: Int, stop: Int) -> String`: characters from `start` (inclusive) to `stop` (exclusive); aborts with `R0002` unless 0 ≤ start ≤ stop ≤ len
- `to_lower(x: String) -> String`: a lower-case copy
- `trim(x: String) -> String`: a copy without leading and trailing whitespace
- `is_digit(x: String) -> Bool`: whether a String is exactly one character `0` to `9`
- `parse_int(x: String) -> Option[Int]`: a decimal integer with an optional leading `-`, or `None` if malformed or out of range
- `to_string(x: Int) -> String`: the decimal text of an Int
- `push(inout x: List[T], y: T)`: append a value to a list
- `get(x: List[T], i: Int) -> Option[T]`: the item at an index, or `None`
- `checked_add(a: Int, b: Int) -> Option[Int]`, `checked_sub`, `checked_mul`: the result, or `None` on overflow
- `min(a: Int, b: Int) -> Int`, `max(a: Int, b: Int) -> Int`
- `abs(a: Int) -> Int`: the absolute value; aborts with `R0001` for the smallest Int
- `clamp(x: Int, lo: Int, hi: Int) -> Int`: `max(lo, min(x, hi))`
- `read_line(x: Stdin) -> Result[Option[String], IoError]`: the next line of standard input without its `\n` or `\r\n`, or `None` at the end; a last line without `\n` is still a line
- `read_all(x: Stdin) -> Result[String, IoError]`: the rest of standard input
- `print(x: Stdout or Stderr, text: String)`: write the text and a newline. `Stdout or Stderr` means either handle; only built-ins take such a choice
- `write(x: Stdout or Stderr, text: String)`: write the text
- `read_file(x: Fs, path: String) -> Result[String, IoError]`: the whole file
- `write_file(x: Fs, path: String, text: String) -> Result[Unit, IoError]`: create the file, or replace its contents in place, keeping its permissions and links; a write that fails part-way may leave the file partly written

Added after the list, so not reserved (R11):

- `rename_file(x: Fs, from: String, to: String) -> Result[Unit, IoError]`: move the regular file `from` to `to` in one step, never replacing anything; then `to` holds the bytes `from` held and `from` is gone. `to` exists when the host's lookup of it finds anything, `from` itself under another spelling included. The first failure that applies is returned, and nothing changes: `from` not found, `NotFound(from)`; `from` not a regular file, `Failed(from)`; `to` exists, `Failed(to)`; the folder `to` names missing, `NotFound(to)`; permission refused, `Denied(from)`; anything else, a move across file systems included, `Failed(from)`. The host looks `from` and `to` up, then moves in one call; if another process changes them in between, nothing is still replaced (a `to` made in between is `Failed(to)`), a `from` removed in between is `NotFound(from)`, and a `from` replaced in between is moved as it then is, whatever it is

## Floats

This table lists every operation whose own types take or give a Float: each operator, literal form and built-in function with a `Float` operand, parameter or result, and printing. It has no row for an operation that only moves or counts Floats without reading them, which keeps their bits: storing, copying, passing or returning a Float, putting it in a List, record, choice, Option or Result and taking it out, and the built-in functions whose parameters or results hold values of any type, `get`, `len` and `push`. **Exact bits** means every machine gives the same result: a Float that is not NaN with the same bits, a NaN as a NaN, which prints `NaN` and whose sign and payload are never observable, and the same Bool or the same text. An operation that is not exact states its tolerance in its row in units in the last place, as `within 1 ulp`. A built-in function with a `Float` parameter or result has a row of its own. The cases a row names are in `conformance/r15-numbers-and-text`; each returns a value, which prints as R19 says, the same under `pappaya run` and as a native program. A row whose Today cell says "not yet enforced" does not hold today; the cell names the work that brings it.

| Operation | Gives | Precision | Cases | Today |
|---|---|---|---|---|
| `a + b` | the exact sum, rounded to the nearest Float, ties to even | exact bits | `float-sum`, `float-ties-to-even` | enforced |
| `a - b` | the exact difference, rounded as `+` rounds | exact bits | `float-no-fused-multiply-add` | enforced |
| `a * b` | the exact product, rounded as `+` rounds, never fused with a `+` or `-` around it | exact bits | `float-no-fused-multiply-add`, `float-signed-zero` | enforced |
| `a / b` | the exact quotient, rounded as `+` rounds; a non-zero number over zero is `inf` or `-inf` by the signs of both sides, and zero over zero is NaN | exact bits | `float-subnormals`, `float-infinity-and-nan` | enforced |
| `-a` | `a` with its sign flipped, `0.0` to `-0.0` too | exact bits | `float-signed-zero`, `float-infinity-and-nan` | enforced |
| `a == b` | IEEE equality at any depth: false when either side is NaN, true for `0.0 == -0.0` | exact bits | `float-equality-at-any-depth`, `float-nan-comparisons` | enforced |
| `a != b` | the negation of `a == b` | exact bits | `float-nan-comparisons` | enforced |
| `a < b` | IEEE order: false when either side is NaN, and `-0.0 < 0.0` is false | exact bits | `float-ordering`, `float-nan-comparisons` | enforced |
| `a <= b` | `a < b` or `a == b` | exact bits | `float-ordering`, `float-nan-comparisons` | enforced |
| `a > b` | `b < a` | exact bits | `float-ordering`, `float-nan-comparisons` | enforced |
| `a >= b` | `b <= a` | exact bits | `float-ordering`, `float-nan-comparisons` | enforced |
| a literal (S1.7) | the Float nearest the decimal, ties to even | exact bits | `float-ties-to-even`, `float-printing` | enforced |
| a literal pattern (R7) | a match exactly where `==` holds: `0.0` matches `-0.0`, and NaN matches no literal | exact bits | `float-match-pattern` | enforced |
| printing (R17) | R17's form: the fewest significant digits that read back to the same Float, of those the one nearest its exact value, and of two equally near the one farther from zero; `-0.0` for negative zero, `inf`, `-inf`, and `NaN` for every NaN | exact bits | `float-printing`, `float-nearest-shortest-spelling`, `float-subnormals`, `float-infinity-and-nan` | enforced |

## Limits

Read the **Today** column before relying on an outcome. A row marked “not yet enforced” describes a target. For example, if the host refuses the native program’s initial thread today, it exits with status 2. Status 71 is reserved for a future host failure. When diagnosing a failure, read the [diagnostic stage](diagnostics-v1.md) as well as the exit status. An internal failure and an ordinary program error can share a status.

This table lists the limits the language sets on reading a program and on running it, and what happens when the system refuses a run the memory or the stack it needs: where each lies, what happens there, and in which modes. Limits of the host itself, such as how long a path or a file may be, are not here. The modes are the commands `check`, `run` and `build`; native, a program `build` made, as it runs; budgeted, the step-limited interpreter (`run_main_limited` in `pappaya-interp`) that tests use to stop a run; and no-OS, a target with no operating system. A blank Limit cell continues the row above. A row whose Today cell says "not yet enforced" does not hold today; the cell names the work that brings it to that row's modes. `build` reads a `.pap` file or a folder program through the same check as `check` and `run`, so an English limit holds under `build` exactly when its `check` and `run` row holds, and its `build` row names the same work.

A **host failure** ends a run when the system refuses the program what it needs: the host writes `error: ` and what the system refused to standard error, and exits with status 71 (`EX_OSERR`). It is never an `R` code, and the program cannot see it or catch it. No mode gives it yet.

| Limit | Boundary | Outcome | Modes | Today |
|---|---|---|---|---|
| Nesting of strict code (S3) | 100 levels accepted, 101 refused | `P0008` before any run, status 3 | check, run, build | enforced |
| Nesting of English, as the strict code it maps to (E3) | 100 levels accepted, 101 refused | `P0008` at the sentence (E15), status 3 | check, run | enforced |
| | 100 levels accepted, 101 refused | `P0008` at the sentence, status 3 | build | enforced |
| Readings of one stretch of an English sentence | 64 readings kept; a sentence with a stretch of 65 or more is refused when any reading of it remains | `G0002` at the sentence, status 3 | check, run | enforced |
| | 64 readings kept, as above | `G0002` at the sentence, status 3 | build | enforced |
| Round brackets open at once in one English sentence | 100 accepted, 101 refused | `P0008` at the sentence, its message naming the bracket that goes over, status 3 | check, run | enforced |
| | 100 accepted, 101 refused | `P0008` at the sentence, its message naming the bracket that goes over, status 3 | build | enforced |
| Binary operators in one English value | 256 accepted, 257 refused; `followed by`, `plus`, `minus`, `times`, `divided by` (the one in `the remainder of … divided by …` too), and the `and` and `or` that join conditions, counted in the order they are written across the whole value, every item of a list included, whatever the grouping | `G0010` at the sentence, status 3 | check, run | enforced |
| | 256 accepted, 257 refused, counted as above | `G0010` at the sentence, status 3 | build | enforced |
| Reading work for one English sentence | 1,000,000 reading steps accepted, the next refused; a step is one reading the reader tries for one stretch of the sentence, counted before it is tried, and every reading of the sentence (its inline statements and cases, and the part after `Otherwise, if`) counts toward one total | `G0011` at the sentence, status 3 | check, run | enforced |
| | 1,000,000 reading steps accepted, the next refused | `G0011` at the sentence, status 3 | build | enforced |
| Call depth (R17) | 10,000 calls return, call 10,001 aborts; `main` is the first, and a call to a built-in counts | `R0004`, status 2 | run | enforced |
| | call 10,001 aborts; 10,000 is where the check stops a chain, not a promise that 10,000 calls fit in the stack | `R0004`, status 2 | native | enforced |
| | 10,000 calls return, call 10,001 aborts | `R0004`, returned to the calling test as `Stopped::Halt` | budgeted | enforced |
| One buffer of one value | no language limit below the target's `isize::MAX` bytes, 9,223,372,036,854,775,807 on 64-bit targets; one buffer past it is refused before it is reserved | host failure, status 71 | run | not yet enforced: interpreter allocation checks |
| | one buffer over the target's `isize::MAX` bytes, 9,223,372,036,854,775,807 on 64-bit targets | host failure, status 71 | native | not yet enforced: native resource checks |
| | one buffer over the target's `isize::MAX` bytes, 9,223,372,036,854,775,807 on 64-bit targets; a value's buffers together may pass it and are billed in steps | `Stopped::OutOfSteps` before the buffer is reserved, for the operations and built-ins priced before they run; `read_line`, `read_all` and `read_file` are billed by weight after the host has allocated their text, with no `isize::MAX` check on that weight | budgeted | enforced |
| Allocation the system refuses | no language limit | host failure, status 71, for the reservations a program's values make; any other allocation ends the process as in native | run | not yet enforced: interpreter allocation checks |
| | no language limit | host failure, returned to the calling test | budgeted | not yet enforced: interpreter allocation checks |
| | no language limit | Rust's allocator writes its own message and raises the abort signal; no host-failure message and no status from the host | native | enforced |
| Thread refused at start | the system refuses the 1,024 MiB stack the program runs on | host failure, status 71 | native | not yet enforced: native resource checks |
| Memory of a budgeted run | the step budget times 1,024 bytes, plus 1,048,576 bytes | `Stopped::OutOfSteps`, returned to the calling test | budgeted | not yet enforced: interpreter allocation checks |
| Steps of a budgeted run | the steps given to `run_main_limited`, at most 18,446,744,073,709,551,615 | `Stopped::OutOfSteps`, returned to the calling test | budgeted | enforced |
| No operating system | call depth 10,000, as R17, and the heap the board declares | the abort's code (`R0001` to `R0005`), or the host-failure message, written to the board's byte sink, then a halt; no status, as no operating system receives one | no-OS | not yet enforced: bare metal support |

- Reading of an English sentence stops when it reaches inside its 101st open round bracket, at its 257th binary operator, at its 1,000,001st reading step, or at its end. On what was read up to there, only the first of these is reported: nesting (`P0008`), then the operator count (`G0010`), then reading work (`G0011`). A bracket the reading never reached is not counted. A sentence read to its end nests as deep as the strict code it maps to, and its nesting refusal names the operator that takes that code to level 101, when one does; a sentence that stopped is refused for nesting only when the operators it read already take its value past level 100 from level 3, the shallowest level a statement gives a value, and that refusal names no operator. A refusal that names a bracket or an operator also gives the file, line and column of that word.
- The step budget and its memory ceiling are not part of the language: no command and no binary exposes them, and `run` and native have no budget, so a run may go on forever.
- Until native resource checks are implemented, a native program whose thread is refused writes why to standard error and exits with status 2.

## Editions and upgrades

The edition policy, and what an upgrade does to an approved, locked program and to a durable run's journal, are specified in `spec/editions-v0.md`.

## Diagnostic codes

| Code | Rule | Meaning |
| --- | --- | --- |
| P0001 | S2 | unexpected token |
| P0002 | S1 | unterminated string |
| P0003 | S1 | unknown character |
| P0004 | S1 | reserved word used as a name |
| P0006 | S1 | number out of range |
| P0007 | S1 | reserved for the effects chapter |
| P0008 | S3 | nested too deeply |
| P0009 | S1 | Pappaya has no comments |
| E0100 | R1 | type mismatch |
| E0101 | R3 | unknown name |
| E0102 | R3 | unknown function |
| E0103 | R1 | wrong number of arguments |
| E0104 | R1 | unknown field |
| E0105 | R7 | match does not cover every case |
| E0106 | R1 | unknown type |
| E0108 | R7 | unknown option |
| E0109 | R7 | wrong number of option values |
| E0110 | R1 | record literal fields do not match the record |
| E0111 | R8 | condition is not Bool |
| E0112 | R3 | cannot infer type; add a type |
| E0113 | R11 | duplicate definition |
| E0115 | R8 | for loop needs a List |
| E0116 | R1 | bad index |
| E0118 | R7 | pattern does not fit the value |
| E0119 | R9 | function may end without returning a value |
| E0121 | R17 | main is missing or takes parameters the host cannot give |
| E0122 | R18 | handle used outside a parameter, or an argument that is not a name |
| E0123 | R18 | mode word on a handle, or on main's `List[String]` argument |
| E0124 | R18 | main asks for the same input twice |
| E0200 | R4 | assignment to an immutable value |
| E0201 | R6 | exclusivity violation |
| E0202 | R5 | missing argument mode marker |
| E0203 | R5 | use after sink |
| E0204 | R10 | try used outside a matching Result function |
| E0206 | R5 | inout argument is not a mutable place |
| E0207 | R5 | argument mode marker does not match the parameter |
| E0401 | R11 | global mutable state is not allowed |
| R0001 | R1 | integer overflow |
| R0002 | R15 | index out of range |
| R0003 | R15 | division by zero |
| R0004 | R17 | call depth over 10,000 |
| R0005 | R18 | output could not be written |
