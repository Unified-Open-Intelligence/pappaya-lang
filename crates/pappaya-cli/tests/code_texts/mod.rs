use pappaya_cli::conformance::unescape;

pub const PINNED: [(&str, &str); 52] = [
    (
        "P0001",
        "The marked word or sign does not fit the grammar at this place. Check it and what stands just before it: a missing closing bracket shows up at the next word, and so does a missing semicolon, except where the message offers to insert `;`. Names of functions and values start with a small letter or `_`, and names of types, options and constants with a capital. The message says what the grammar takes there.",
    ),
    (
        "P0002",
        "The text has no closing double quote on the line where it starts. Add the quote there, and write `\\n` for a line break inside the text. A backslash just before a quote makes that quote part of the text, so write `\\\\` for a backslash.",
    ),
    (
        "P0003",
        "The reader cannot use this character here. Outside text, remove a stray sign, an unusual space or an invisible character, and write names with the letters a to z in either case, digits and `_`. Text takes straight double quotes. Inside text, a backslash can start only `\\n`, `\\t`, `\\\"` and `\\\\`.",
    ),
    (
        "P0004",
        "This word has a fixed job in the language, so it does not fit this place. Where a name belongs, pick another one and use it everywhere. Where a value belongs, an `if` or a `match` gives none: write it as a statement of its own that sets a `var` or returns.",
    ),
    (
        "P0006",
        "The number is outside the range of its type. An Int lies from -9223372036854775808 to 9223372036854775807, and a Float must be small enough to be finite. Write a number in that range, with any minus sign directly before its digits.",
    ),
    (
        "P0007",
        "The words `once` and `cancellable` are set aside for a later chapter of the language and cannot stand in a program yet, except inside text. Pick another name or leave the word out.",
    ),
    (
        "P0008",
        "Code can nest up to 100 levels, and so can the round brackets of one English sentence. A chain such as `a + b + c` goes a level deeper with each operator. Take an inner part out: give a value a name of its own, move steps into a function or procedure, or put a deeply nested type in a record.",
    ),
    (
        "P0009",
        "Pappaya reads every line. Remove the comment and keep notes in a separate document.",
    ),
    (
        "E0100",
        "A value has a type that its place does not take, such as an argument, an assigned value, an item of a list or a side of an operator. Change the value, or the type written for its place. Nothing is converted on its own: turn an Int into text with `to_string(n)`, or `n as text` in English. A return gives a value exactly when the function has a result type.",
    ),
    (
        "E0101",
        "No variable or constant with this name exists here. Check the spelling, or introduce the name earlier in the same block or in one around it. A function sees only its own parameters and variables and the constants of the program.",
    ),
    (
        "E0102",
        "The call names no function of the program and no built-in function. Check the spelling, or add a function with this name.",
    ),
    (
        "E0103",
        "The call gives more or fewer values than the function takes. Give one value for each parameter, in the order of the definition.",
    ),
    (
        "E0104",
        "The value has no field of this name. Only a record has fields, and only those in its definition. Check the spelling of the field and the type of the value it is read from.",
    ),
    (
        "E0105",
        "Some value has no case in this match. Add a case for each option the message names, or one catch-all case: `_` in strict code, `Otherwise` in English. An Int, a String and any other type without a fixed set of options always need the catch-all.",
    ),
    (
        "E0106",
        "This is not a type the program can use here. Check the spelling against the built-in types and the program's own definitions. `List` and `Option` take one type in square brackets, `Result` takes two, and no other type takes any. Only a struct is built with fields in braces, and only an enum has options after a dot.",
    ),
    (
        "E0108",
        "The choice has no option of this name. Check the spelling against the definition of the choice, or add the option there.",
    ),
    (
        "E0109",
        "The option carries the number of values its definition lists. Give exactly that many when you build it, and write one name or `_` for each in a pattern. An option that carries none has no parentheses.",
    ),
    (
        "E0110",
        "A record needs every field of its definition, each given once, and no others. Add the missing fields and remove any extra or repeated ones.",
    ),
    (
        "E0111",
        "The condition of an if or a while must be a Bool. Write a comparison, such as `count > 0`, or another value that is true or false.",
    ),
    (
        "E0112",
        "Nothing here settles the whole type of this value, as with an empty list or a `None` on its own. Introduce it with its type written, as in `let xs: List[Int] = [];`, and use that name here. In English the kind goes in brackets after the name, as in `Let the x (optional number) be no value.`",
    ),
    (
        "E0113",
        "The name is already taken here: by a built-in, by another definition, by a field, option or parameter of the same definition, or by a local still in scope. Pick another name or remove the new definition. To change a variable, assign to it instead of introducing it again.",
    ),
    (
        "E0115",
        "A for loop visits the items of a List, and the value given to it is not one. Give it a List: for the characters of a String, that is the result of `chars`. To count, use a while loop, or in English a sentence such as `For each n from 1 to 3, say the n.`",
    ),
    (
        "E0116",
        "Only a List has items to take by position, and the position must be an Int. Check the types of both. Take part of a String with `substring`, or in English with `the part of`.",
    ),
    (
        "E0118",
        "The pattern can never match this value. Use a literal of the value's own type, an option of its own choice, `Some` or `None` for an Option, `Ok` or `Err` for a Result, or the catch-all `_`.",
    ),
    (
        "E0119",
        "The function has a result type, but some path reaches its end without a return. Return in every branch, or put a return after the last if, match or loop. A path past the end of a loop counts too.",
    ),
    (
        "E0121",
        "A program starts at `function main`, whose parameters can only be `Stdin`, `Stdout`, `Stderr`, `Fs` and `List[String]`. Add main if it is missing. Remove any other parameter and work its value out inside main.",
    ),
    (
        "E0122",
        "A handle, which is a `Stdin`, `Stdout`, `Stderr` or `Fs`, can only be a parameter of a function, passed on to another function by its name. It cannot be stored, returned, compared or part of another type. Give each function that needs the handle a parameter for it, and pass the name alone.",
    ),
    (
        "E0123",
        "A handle parameter takes no `inout` or `sink`, and neither does the `List[String]` parameter of main. Remove the word there and in any call that passes it. To change the arguments, copy them into a var first.",
    ),
    (
        "E0124",
        "The parameters of main ask for one input twice, and the host gives each input once. Keep one parameter of that type and use its name wherever the input is needed.",
    ),
    (
        "E0200",
        "This value cannot change. Introduce it with `var` instead of `let`, or in English with `Start` instead of `Let`. Anything else that is fixed, such as a parameter without a mode word, a loop item, a name bound by a case or a constant, is first copied into a variable introduced that way.",
    ),
    (
        "E0201",
        "A variable passed with `inout` can appear nowhere else in the same call and cannot be assigned in the same statement. Split the statement: give the other value, or the result of the call, a name of its own first, then use that name.",
    ),
    (
        "E0202",
        "The parameter is `inout` or `sink`, and the call must say so before the argument, as in `push(inout xs, 1)`. Write the word the definition gives. An `inout` argument must also be a place that can change, such as a var.",
    ),
    (
        "E0203",
        "The variable was given away with `sink`, or as a taken argument in English, so it holds no value here. Use it before that call, give the call a copy with a name of its own, or assign the variable a new value first. In a loop, do this before the body ends.",
    ),
    (
        "E0204",
        "A `?`, or an English sentence that stops on failure, needs a Result inside a function that returns a Result with the same error type. Remove the `?` from any other value. Otherwise give the function such a result type, or match on the Result and handle the error where it occurs.",
    ),
    (
        "E0206",
        "An `inout` argument, or a changed one in English, must be a place that can change: a var, an `inout` or `sink` parameter, or a field or item of one. Copy the value into a var first, or introduce it in English with `Start`, and pass that name.",
    ),
    (
        "E0207",
        "The word before the argument is not the one its parameter has. Write `inout` only for an `inout` parameter, `sink` only for a `sink` parameter, and no word for any other.",
    ),
    (
        "E0401",
        "Outside functions, a value is a constant: a `let` with one literal, such as a number, a text, true or false. Move a `var` into a function and pass it to the functions that need it. Write a worked-out constant as its result, or work it out inside a function.",
    ),
    (
        "R0001",
        "A whole-number result went past the range of an Int, -9223372036854775808 to 9223372036854775807. Check the numbers before the operation. `checked_add`, `checked_sub` and `checked_mul` give `None` instead of stopping the program.",
    ),
    (
        "R0002",
        "A position was outside the list, or the ends of a part of a text did not fit it. Positions start at 0, so the last item stands at one less than the length, and the start of a part cannot come after its end. Check against the length first, or use `get`, which gives an Option.",
    ),
    (
        "R0003",
        "The divisor was zero when the program ran. Check it before taking a quotient or remainder.",
    ),
    (
        "R0004",
        "The program had 10,000 calls open, each made inside the one before, and made one more. Give a function that calls itself a condition that stops it sooner, or use a loop.",
    ),
    (
        "R0005",
        "The program could not write its output or its result. Check that the program reading it is still running, that the stream is open for writing and that the disk has room.",
    ),
    (
        "G0001",
        "No form of exact English fits the sentence. Compare it, word by word, with the nearest forms the refusal shows. A call starts with the name of a procedure the program defines. A heading is `#`, one space and a title that starts with a letter. Pappaya has no comments.",
    ),
    (
        "G0002",
        "The sentence can be read in more than one way, and none is chosen. Put round brackets around the parts that belong together, such as conditions joined with both `and` and `or`. Make a note agree with its comparison. Put an if that follows the comma of another if in a numbered step.",
    ),
    (
        "G0003",
        "A part of the sentence does not fit its place, and the message says what is wrong with it or what can stand there. A name in plain words holds no reserved word, such as `result` or `next`, and each of its words begins with a letter. A number has no commas or units, a text closes on its own line, and a list of two or more items has `and` before the last one.",
    ),
    (
        "G0004",
        "A name in plain words holds a number, such as `3` or `three`, or a limit word, such as `most`, `over` or `once`. Choose a name without it, or join the digit to a word, as in `top3`. Any name but an adjective's can also be quoted as strict code writes it, as in `'top_3'`. If the number is a value of its own, put a word such as `plus` before it.",
    ),
    (
        "G0005",
        "Nothing the sentence can use here has this name. Check the spelling, make a value in a sentence above the one that uses it, and add the definition of a missing kind or option. A name made in a step ends with its list of steps, and a procedure does not see the names of the main program. The condition of an adjective can use only `it`, constants, options and other adjectives, so put any other test in an if.",
    ),
    (
        "G0006",
        "The name or title is already taken, or a definition is made twice. Give each chapter a title of its own, where letter case makes no difference. Give the new kind, option, constant, adjective, procedure or value a name that nothing else in the program and nothing built in has, or remove the repeated sentence. A procedure with the name of a sentence form, such as `rename file`, needs another name before that form is used.",
    ),
    (
        "G0007",
        "The sentence, its number or its colon stands where it is not allowed, and the message says which rule it breaks. Statements belong in the main file, and a definition is never a numbered step. Steps count up from 1, with none missing, right under a sentence that ends with a colon, and only an if, an Otherwise, a loop, a `Depending on`, a case or a procedure ends so. An Otherwise follows its if in the same chapter, with the same number when the if is a step, and under a `Depending on` it takes the next number. `Give back` belongs in a procedure with `giving` or a program that gives back a kind, and `Stop` where no value is given back. `Do nothing` stands alone, `Depending on` never follows a comma, and `the arguments` belong to the main program.",
    ),
    (
        "G0009",
        "A value has a kind this phrase does not take, or the sentence drops a remainder or a failure without saying so. `followed by` joins two texts, so write `the n as text` for a whole number. `plus` and `Add` do not join texts, so use `followed by`. `the number of items in` takes a list, `the number of characters in` takes a text, and an empty list needs the kind wanted there. Whole numbers divided need `(the remainder is dropped)`. For a call on its own that can fail, `Work out the outcome of` drops the failure and goes on. `Work out the result of`, with `(stopping on failure)` after the call, stops there and gives the failure back, where the procedure or the program gives back the same failure. As a value, the call needs `the outcome of` before the name, or `(stopping on failure)` after the result.",
    ),
    (
        "G0010",
        "One value can hold up to 256 joining words, such as `plus`, `followed by`, `and` and `or`. Give parts of it names of their own in earlier sentences, then join those names.",
    ),
    (
        "G0011",
        "Reading this sentence takes more than a million steps. Break a long condition or nested phrase into shorter sentences that name its parts. Build a long list by adding items to it in later sentences.",
    ),
];

const EXAMPLES: &str = r#"
P0001 ~ function f(a: Int) -> List[Int] { return [a]; } function main(out: Stdout) { f(1)[0] = 2; } ~ function f(a: Int) -> List[Int] { return [a]; } function main(out: Stdout) { var b = f(1); b[0] = 2; }
P0001 ~ function main(out: Stdout) { let a = 1 let b = 2; } ~ function main(out: Stdout) { let a = 1; let b = 2; }
P0001 ~ function main(out: Stdout) { let Total = 1; } ~ function main(out: Stdout) { let total = 1; }
P0001 ~ function main(out: Stdout) { if 1 < 2 < 3 { } } ~ function main(out: Stdout) { if 1 < 2 and 2 < 3 { } }
P0001 ~ enum Empty { } function main(out: Stdout) {  } ~ enum Empty { One } function main(out: Stdout) {  }
P0001 ~ let K = (1); function main(out: Stdout) {  } ~ let K = 1; function main(out: Stdout) {  }
P0001 ~ function main(out: Stdout) { let a = 1 let b = 2; } ~ function main(out: Stdout) { let a = 1; let b = 2; }
P0002 ~ function main(out: Stdout) { print(out, "one\ntwo"); } ~ function main(out: Stdout) { print(out, "one\\ntwo"); }
P0002 ~ function main(out: Stdout) { print(out, "a\\"); } ~ function main(out: Stdout) { print(out, "a\\\\"); }
P0003 ~ function main(out: Stdout) { let café = 1; } ~ function main(out: Stdout) { let cafe = 1; }
P0003 ~ function main(out: Stdout) { print(out, “hi”); } ~ function main(out: Stdout) { print(out, "hi"); }
P0003 ~ function main(out: Stdout) { print(out, "a\\qb"); } ~ function main(out: Stdout) { print(out, "a\\\\qb"); }
P0003 ~ function main(out: Stdout) { let a = 1; } ~ function main(out: Stdout) { let a = 1; }
P0003 ~ function main(out: Stdout) { let a = 1 & 2; } ~ function main(out: Stdout) { let a = 1 + 2; }
P0004 ~ function main(out: Stdout) { let match = 1; } ~ function main(out: Stdout) { let found = 1; }
P0004 ~ function main(out: Stdout) { let a = if true { 1 } else { 2 }; } ~ function main(out: Stdout) { var a = 2; if true { a = 1; } }
P0004 ~ function main(out: Stdout) { let true = 1; } ~ function main(out: Stdout) { let yes = 1; }
P0006 ~ function main(out: Stdout) { let a = 9223372036854775808; } ~ function main(out: Stdout) { let a = 9223372036854775807; }
P0006 ~ function main(out: Stdout) { let a = - 9223372036854775808; } ~ function main(out: Stdout) { let a = -9223372036854775808; }
P0006 ~ function main(out: Stdout) { let a = 1000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000.0; } ~ function main(out: Stdout) { let a = 1000000000000000000000000000000.0; }
P0007 ~ function main(out: Stdout) { let once = 1; } ~ function main(out: Stdout) { let first = 1; }
P0007 ~ once function main(out: Stdout) {  } ~ function main(out: Stdout) {  }
P0009 ~ function main(out: Stdout) {  } // note ~ function main(out: Stdout) {  }
P0009 ~ /* note */ function main(out: Stdout) {  } ~ function main(out: Stdout) {  }
E0100 ~ function main(out: Stdout) { print(out, 1); } ~ function main(out: Stdout) { print(out, to_string(1)); }
E0100 ~ function main(out: Stdout) { let a: Int = true; } ~ function main(out: Stdout) { let a: Bool = true; }
E0100 ~ function main(out: Stdout) { let a = [1, true]; } ~ function main(out: Stdout) { let a = [1, 2]; }
E0100 ~ function main(out: Stdout) { let a = 1 + 1.5; } ~ function main(out: Stdout) { let a = 1.0 + 1.5; }
E0100 ~ function main(out: Stdout) { if [1] < [2] { } } ~ function main(out: Stdout) { if [1][0] < [2][0] { } }
E0100 ~ function main(out: Stdout) { return 1; } ~ function main(out: Stdout) { return; }
E0100 ~ function f() -> Int { return; } function main(out: Stdout) {  } ~ function f() -> Int { return 1; } function main(out: Stdout) {  }
E0100 ~ function main(out: Stdout) { let a = 1; print(a, "x"); } ~ function main(out: Stdout) { let a = 1; print(out, "x"); }
E0100 ~ function main(out: Stdout) { if 1 and true { } } ~ function main(out: Stdout) { if 1 == 1 and true { } }
E0100 ~ Let the total be 3 plus true. ~ Let the total be 3 plus 1.
E0100 ~ Let the total (text) be 3. ~ Let the total (text) be 3 as text.
E0101 ~ function main(out: Stdout) { let total = 1; let a = totl; } ~ function main(out: Stdout) { let total = 1; let a = total; }
E0101 ~ function main(out: Stdout) { if true { let a = 1; } let b = a; } ~ function main(out: Stdout) { let a = 1; let b = a; }
E0101 ~ function f() { let b = a; } function main(out: Stdout) { let a = 1; f(); } ~ function f(a: Int) { let b = a; } function main(out: Stdout) { let a = 1; f(a); }
E0102 ~ function main(out: Stdout) { prnt(out, "a"); } ~ function main(out: Stdout) { print(out, "a"); }
E0102 ~ function main(out: Stdout) { f(); } ~ function f() { } function main(out: Stdout) { f(); }
E0103 ~ function main(out: Stdout) { print(out); } ~ function main(out: Stdout) { print(out, "a"); }
E0103 ~ function f(n: Int) -> Int { return n; } function main(out: Stdout) { let a = f(1, 2); } ~ function f(n: Int) -> Int { return n; } function main(out: Stdout) { let a = f(1); }
E0104 ~ struct Item { price: Int } function main(out: Stdout) { let i = Item { price: 1 }; let a = i.prise; } ~ struct Item { price: Int } function main(out: Stdout) { let i = Item { price: 1 }; let a = i.price; }
E0104 ~ struct Item { price: Int } function main(out: Stdout) { let i = 1; let a = i.price; } ~ struct Item { price: Int } function main(out: Stdout) { let i = Item { price: 1 }; let a = i.price; }
E0105 ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { match Color.Red { Color.Red => { } } } ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { match Color.Red { Color.Red => { } Color.Mix(_) => { } } }
E0105 ~ function main(out: Stdout) { match 1 { 1 => { } } } ~ function main(out: Stdout) { match 1 { 1 => { } _ => { } } }
E0105 ~ function main(out: Stdout) { match true { true => { } } } ~ function main(out: Stdout) { match true { true => { } false => { } } }
E0105 ~ Let the x be 1.\nDepending on the x:\n1. If it is 1, say 1.\n ~ Let the x be 1.\nDepending on the x:\n1. If it is 1, say 1.\n2. Otherwise, say 2.\n
E0106 ~ function main(out: Stdout) { let a: Integer = 1; } ~ function main(out: Stdout) { let a: Int = 1; }
E0106 ~ function main(out: Stdout) { let a: List = [1]; } ~ function main(out: Stdout) { let a: List[Int] = [1]; }
E0106 ~ function main(out: Stdout) { let a: Int[Int] = 1; } ~ function main(out: Stdout) { let a: Int = 1; }
E0106 ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { let a = Color { }; } ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { let a = Color.Red; }
E0106 ~ struct Item { price: Int } function main(out: Stdout) { let a = Item.Price; } ~ struct Item { price: Int } function main(out: Stdout) { let a = Item { price: 1 }; }
E0108 ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { let a = Color.Rde; } ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { let a = Color.Red; }
E0108 ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { match Color.Red { Color.Blue => { } _ => { } } } ~ enum Color { Red, Blue } function main(out: Stdout) { match Color.Red { Color.Blue => { } _ => { } } }
E0109 ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { let a = Color.Mix(1, 2); } ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { let a = Color.Mix(1); }
E0109 ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { let a = Color.Red(1); } ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { let a = Color.Red; }
E0109 ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { match Color.Red { Color.Mix => { } _ => { } } } ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { match Color.Red { Color.Mix(_) => { } _ => { } } }
E0110 ~ struct Item { price: Int } function main(out: Stdout) { let i = Item { }; } ~ struct Item { price: Int } function main(out: Stdout) { let i = Item { price: 1 }; }
E0110 ~ struct Item { price: Int } function main(out: Stdout) { let i = Item { price: 1, price: 2 }; } ~ struct Item { price: Int } function main(out: Stdout) { let i = Item { price: 1 }; }
E0110 ~ struct Item { price: Int } function main(out: Stdout) { let i = Item { price: 1, size: 2 }; } ~ struct Item { price: Int } function main(out: Stdout) { let i = Item { price: 1 }; }
E0111 ~ function main(out: Stdout) { let count = 1; if count { } } ~ function main(out: Stdout) { let count = 1; if count > 0 { } }
E0111 ~ function main(out: Stdout) { while "a" { } } ~ function main(out: Stdout) { while "a" == "b" { } }
E0112 ~ function main(out: Stdout) { let xs = []; } ~ function main(out: Stdout) { let xs: List[Int] = []; }
E0112 ~ function main(out: Stdout) { let n = len([]); } ~ function main(out: Stdout) { let xs: List[Int] = []; let n = len(xs); }
E0112 ~ function main(out: Stdout) { for a in [] { } } ~ function main(out: Stdout) { let xs: List[Int] = []; for a in xs { } }
E0112 ~ function main(out: Stdout) { if None == None { } } ~ function main(out: Stdout) { let a: Option[Int] = None; if a == None { } }
E0112 ~ function main(out: Stdout) { match None { _ => { } } } ~ function main(out: Stdout) { let a: Option[Int] = None; match a { _ => { } } }
E0112 ~ Let the x be no value. ~ Let the x (optional number) be no value.
E0113 ~ function main(out: Stdout) { var a = 1; var a = 2; } ~ function main(out: Stdout) { var a = 1; a = 2; }
E0113 ~ function len() { } function main(out: Stdout) {  } ~ function length() { } function main(out: Stdout) {  }
E0113 ~ function f() { } function f() { } function main(out: Stdout) {  } ~ function f() { } function main(out: Stdout) {  }
E0113 ~ struct A { b: Int, b: Int } function main(out: Stdout) {  } ~ struct A { b: Int, c: Int } function main(out: Stdout) {  }
E0113 ~ enum A { B, B } function main(out: Stdout) {  } ~ enum A { B, C } function main(out: Stdout) {  }
E0113 ~ function f(a: Int, a: Int) { } function main(out: Stdout) {  } ~ function f(a: Int, b: Int) { } function main(out: Stdout) {  }
E0113 ~ Start the x at 1.\nStart the x at 2. ~ Start the x at 1.\nSet the x to 2.
E0115 ~ function main(out: Stdout) { for c in "abc" { } } ~ function main(out: Stdout) { for c in chars("abc") { } }
E0115 ~ function main(out: Stdout) { for n in 3 { } } ~ function main(out: Stdout) { var n = 0; while n < 3 { n = n + 1; } }
E0115 ~ For each c in "abc", say the c. ~ For each c in the result of chars using "abc", say the c.
E0115 ~ For each n in 3, say the n. ~ For each n from 1 to 3, say the n.
E0116 ~ function main(out: Stdout) { let a = "abc"[0]; } ~ function main(out: Stdout) { let a = substring("abc", 0, 1); }
E0116 ~ function main(out: Stdout) { let a = [1, 2][1.0]; } ~ function main(out: Stdout) { let a = [1, 2][1]; }
E0116 ~ Say the item at position 0 in "abc". ~ Say the part of "abc" from 0 to 1 (1 is not included).
E0118 ~ function main(out: Stdout) { match 1 { "a" => { } _ => { } } } ~ function main(out: Stdout) { match 1 { 1 => { } _ => { } } }
E0118 ~ function main(out: Stdout) { match 1 { None => { } _ => { } } } ~ function main(out: Stdout) { let a: Option[Int] = None; match a { None => { } _ => { } } }
E0118 ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { match 1 { Color.Red => { } _ => { } } } ~ enum Color { Red, Mix(Int) } function main(out: Stdout) { match Color.Red { Color.Red => { } _ => { } } }
E0118 ~ function main(out: Stdout) { match Some(1) { Ok(a) => { } _ => { } } } ~ function main(out: Stdout) { match Some(1) { Some(a) => { } _ => { } } }
E0119 ~ function f(a: Int) -> Int { if a > 0 { return 1; } } function main(out: Stdout) {  } ~ function f(a: Int) -> Int { if a > 0 { return 1; } return 0; } function main(out: Stdout) {  }
E0119 ~ function f(a: Int) -> Int { while a > 0 { return 1; } } function main(out: Stdout) {  } ~ function f(a: Int) -> Int { while a > 0 { return 1; } return 0; } function main(out: Stdout) {  }
E0119 ~ function f(a: Int) -> Int { while true { return 1; } } function main(out: Stdout) {  } ~ function f(a: Int) -> Int { while true { return 1; } return 0; } function main(out: Stdout) {  }
E0119 ~ function f(a: Int) -> Int { for b in [a] { return b; } } function main(out: Stdout) {  } ~ function f(a: Int) -> Int { for b in [a] { return b; } return 0; } function main(out: Stdout) {  }
E0119 ~ function f(a: Int) -> Int { match a { 1 => { return 1; } _ => { } } } function main(out: Stdout) {  } ~ function f(a: Int) -> Int { match a { 1 => { return 1; } _ => { return 0; } } } function main(out: Stdout) {  }
E0119 ~ function f(a: Int) -> Int {  } function main(out: Stdout) {  } ~ function f(a: Int) -> Int { return 0; } function main(out: Stdout) {  }
E0121 ~ function start() { } ~ function main() { }
E0121 ~ function main(n: Int) { } ~ function main() { let n = 1; }
E0122 ~ function main(out: Stdout) { let o = out; print(o, "a"); } ~ function main(out: Stdout) { print(out, "a"); }
E0122 ~ struct A { o: Stdout } function main(out: Stdout) {  } ~ function f(o: Stdout) { } function main(out: Stdout) { f(out); }
E0122 ~ function f() -> Stdout { return f(); } function main(out: Stdout) {  } ~ function f(o: Stdout) { } function main(out: Stdout) { f(out); }
E0122 ~ function main(out: Stdout) { print("a", "b"); } ~ function main(out: Stdout) { print(out, "b"); }
E0122 ~ function main(out: Stdout) { if out == out { } } ~ function main(out: Stdout) {  }
E0123 ~ function main(inout out: Stdout) {  } ~ function main(out: Stdout) {  }
E0123 ~ function main(sink args: List[String]) {  } ~ function main(args: List[String]) { var words = args; push(inout words, "a"); }
E0123 ~ function f(inout o: Stdout) { } function main(out: Stdout) {  } ~ function f(o: Stdout) { } function main(out: Stdout) { f(out); }
E0124 ~ function main(a: Stdout, b: Stdout) {  } ~ function main(a: Stdout) {  }
E0200 ~ function main(out: Stdout) { let a = 1; a = 2; } ~ function main(out: Stdout) { var a = 1; a = 2; }
E0200 ~ function f(a: Int) { a = 2; } function main(out: Stdout) {  } ~ function f(a: Int) { var b = a; b = 2; } function main(out: Stdout) {  }
E0200 ~ function main(out: Stdout) { for a in [1] { a = 2; } } ~ function main(out: Stdout) { for a in [1] { var b = a; b = 2; } }
E0200 ~ function main(out: Stdout) { match Some(1) { Some(a) => { a = 2; } None => { } } } ~ function main(out: Stdout) { match Some(1) { Some(a) => { var b = a; b = 2; } None => { } } }
E0200 ~ Let the x be 1.\nSet the x to 2. ~ Start the x at 1.\nSet the x to 2.
E0200 ~ For each n in a list of 1 and 2:\n1. Add 1 to the n. ~ For each n in a list of 1 and 2:\n1. Start the m at the n.\n2. Add 1 to the m.
E0201 ~ function f(inout a: Int) -> Int { a = a + 1; return a; } function g(inout a: Int, b: Int) { a = b; } function main(out: Stdout) { var a = 1; g(inout a, a); } ~ function f(inout a: Int) -> Int { a = a + 1; return a; } function g(inout a: Int, b: Int) { a = b; } function main(out: Stdout) { var a = 1; let b = a; g(inout a, b); }
E0201 ~ function f(inout a: Int) -> Int { a = a + 1; return a; } function g(inout a: Int, b: Int) { a = b; } function main(out: Stdout) { var a = 1; a = f(inout a); } ~ function f(inout a: Int) -> Int { a = a + 1; return a; } function g(inout a: Int, b: Int) { a = b; } function main(out: Stdout) { var a = 1; let b = f(inout a); a = b; }
E0201 ~ function f(inout a: Int) -> Int { a = a + 1; return a; } function g(inout a: Int, b: Int) { a = b; } function main(out: Stdout) { var xs = [0]; g(inout xs[xs[0]], 1); } ~ function f(inout a: Int) -> Int { a = a + 1; return a; } function g(inout a: Int, b: Int) { a = b; } function main(out: Stdout) { var xs = [0]; let i = xs[0]; g(inout xs[i], 1); }
E0202 ~ function main(out: Stdout) { var xs = [1]; push(xs, 2); } ~ function main(out: Stdout) { var xs = [1]; push(inout xs, 2); }
E0202 ~ function f(sink a: Int) { } function main(out: Stdout) { f(1); } ~ function f(sink a: Int) { } function main(out: Stdout) { f(sink 1); }
E0203 ~ function f(sink a: Int) { } function main(out: Stdout) { let a = 1; f(sink a); let b = a; } ~ function f(sink a: Int) { } function main(out: Stdout) { let a = 1; let b = a; f(sink a); }
E0203 ~ function f(sink a: Int) { } function main(out: Stdout) { let a = 1; f(sink a); let b = a; } ~ function f(sink a: Int) { } function main(out: Stdout) { let a = 1; let c = a; f(sink c); let b = a; }
E0203 ~ function f(sink a: Int) { } function main(out: Stdout) { var a = 1; f(sink a); let b = a; } ~ function f(sink a: Int) { } function main(out: Stdout) { var a = 1; f(sink a); a = 2; let b = a; }
E0203 ~ function f(sink a: Int) { } function main(out: Stdout) { let a = 1; for n in [1, 2] { f(sink a); } } ~ function f(sink a: Int) { } function main(out: Stdout) { let a = 1; for n in [1, 2] { let c = a; f(sink c); } }
E0203 ~ To drop using n (number, taken):\n1. Say the n.\n\nLet the x be 1.\nDrop using the x.\nSay the x. ~ To drop using n (number, taken):\n1. Say the n.\n\nLet the x be 1.\nLet the y be the x.\nDrop using the y.\nSay the x.
E0204 ~ function main(out: Stdout) { let a = 1?; } ~ function main(out: Stdout) { let a = 1; }
E0204 ~ function r() -> Result[Int, String] { return Ok(1); } function main(out: Stdout) { let a = r()?; } ~ function r() -> Result[Int, String] { return Ok(1); } function main(out: Stdout) { match r() { Ok(a) => { } Err(e) => { } } }
E0204 ~ function r() -> Result[Int, String] { return Ok(1); } function main() { let a = r()?; } ~ function r() -> Result[Int, String] { return Ok(1); } function main() -> Result[Unit, String] { let a = r()?; return Ok(()); }
E0204 ~ function r() -> Result[Int, String] { return Ok(1); } function main() -> Result[Unit, Int] { let a = r()?; return Ok(()); } ~ function r() -> Result[Int, String] { return Ok(1); } function main() -> Result[Unit, String] { let a = r()?; return Ok(()); }
E0206 ~ function main(out: Stdout) { let xs = [1]; push(inout xs, 2); } ~ function main(out: Stdout) { var xs = [1]; push(inout xs, 2); }
E0206 ~ function main(out: Stdout) { push(inout [1], 2); } ~ function main(out: Stdout) { var xs = [1]; push(inout xs, 2); }
E0206 ~ function f(xs: List[Int]) { push(inout xs, 2); } function main(out: Stdout) {  } ~ function f(xs: List[Int]) { var ys = xs; push(inout ys, 2); } function main(out: Stdout) {  }
E0206 ~ To grow using n (number, changed):\n1. Add 1 to the n.\n\nLet the x be 1.\nGrow using the x. ~ To grow using n (number, changed):\n1. Add 1 to the n.\n\nStart the x at 1.\nGrow using the x.
E0207 ~ function main(out: Stdout) { let a = abs(sink 1); } ~ function main(out: Stdout) { let a = abs(1); }
E0207 ~ function main(out: Stdout) { var xs = [1]; push(sink xs, 2); } ~ function main(out: Stdout) { var xs = [1]; push(inout xs, 2); }
E0207 ~ function f(sink a: Int) { } function main(out: Stdout) { var a = 1; f(inout a); } ~ function f(sink a: Int) { } function main(out: Stdout) { var a = 1; f(sink a); }
E0401 ~ var N = 1; function main(out: Stdout) {  } ~ function main(out: Stdout) { var n = 1; }
E0401 ~ let N = 1 + 2; function main(out: Stdout) {  } ~ let N = 3; function main(out: Stdout) {  }
E0401 ~ let N = [1]; function main(out: Stdout) {  } ~ function main(out: Stdout) { let n = [1]; }
R0001 ~ function main(out: Stdout) { let a = 9223372036854775807; let b = a + 1; } ~ function main(out: Stdout) { let a = 9223372036854775807; let b = checked_add(a, 1); }
R0001 ~ function main(out: Stdout) { let a = -9223372036854775808; let b = abs(a); } ~ function main(out: Stdout) { let a = -9223372036854775808; if a > -9223372036854775808 { let b = abs(a); } }
R0001 ~ function main(out: Stdout) { let a = -9223372036854775808; let b = -a; } ~ function main(out: Stdout) { let a = -9223372036854775808; if a > -9223372036854775808 { let b = -a; } }
R0001 ~ function main(out: Stdout) { let a = -9223372036854775808; let b = a / -1; } ~ function main(out: Stdout) { let a = -9223372036854775808; if a > -9223372036854775808 { let b = a / -1; } }
R0002 ~ function main(out: Stdout) { let xs = [1, 2]; let a = xs[2]; } ~ function main(out: Stdout) { let xs = [1, 2]; let a = xs[1]; }
R0002 ~ function main(out: Stdout) { let xs = [1, 2]; let a = xs[2]; } ~ function main(out: Stdout) { let xs = [1, 2]; let a = get(xs, 2); }
R0002 ~ function main(out: Stdout) { let a = substring("abc", 1, 4); } ~ function main(out: Stdout) { let a = substring("abc", 1, 3); }
R0002 ~ function main(out: Stdout) { let a = substring("abc", 2, 1); } ~ function main(out: Stdout) { let a = substring("abc", 1, 2); }
R0003 ~ function main(out: Stdout) { let a = 0; let b = 1 / a; } ~ function main(out: Stdout) { let a = 0; if a != 0 { let b = 1 / a; } }
R0003 ~ function main(out: Stdout) { let a = 0; let b = 1 % a; } ~ function main(out: Stdout) { let a = 0; if a != 0 { let b = 1 % a; } }
R0004 ~ function f(n: Int) { f(n + 1); } function main() { f(0); } ~ function f(n: Int) { if n < 100 { f(n + 1); } } function main() { f(0); }
G0001 ~ ## Prices\nSay 1. ~ # Prices\nSay 1.
G0001 ~ This program greets people.\nSay 1. ~ Say 1.
G0001 ~ Greet. ~ To greet:\n1. Say "hi".\n\nGreet.
G0001 ~ Each number is big.\nSay 1. ~ Each number is big when it is more than 9.\nSay 1.
G0001 ~ # 2024\nSay 1. ~ # Year 2024\nSay 1.
G0002 ~ If true and true or false, say 1. ~ If (true and true) or false, say 1.
G0002 ~ Let the n be 9.\nIf the n is more than 8 (8 is included), say "ok". ~ Let the n be 9.\nIf the n is more than 8 (8 is not included), say "ok".
G0002 ~ Let the x be 1.\nIf the x is 1, if the x is 2, say "x". ~ Let the x be 1.\nIf the x is 1:\n1. If the x is 2, say "x".
G0003 ~ Let the result be 5. ~ Let the total be 5.
G0003 ~ Let the x be 1,200. ~ Let the x be 1200.
G0003 ~ Let the t be 5pm. ~ Let the t be 5.
G0003 ~ Let the xs be a list of 1, 2, 3. ~ Let the xs be a list of 1, 2 and 3.
G0003 ~ Say "one\ntwo". ~ Say "one\\ntwo".
G0003 ~ To draw using line 2 (number):\n1. Say 1. ~ To draw using line2 (number):\n1. Say 1.
G0003 ~ Let the 'top 3' be 5. ~ Let the 'top_3' be 5.
G0003 ~ Let the xs be a list of 1, 2. ~ Let the xs be a list of 1 and 2.
G0004 ~ Let the top 3 be 5. ~ Let the top3 be 5.
G0004 ~ Let the top 3 be 5. ~ Let the 'top_3' be 5.
G0004 ~ Let the count twice be 1. ~ Let the count be 1.
G0004 ~ Let the count twice be 1. ~ Let the 'count_twice' be 1.
G0004 ~ Let the cat be 1.\nSay the cat 2. ~ Let the cat be 1.\nSay the cat plus 2.
G0004 ~ Each box has: price two (number).\nSay 1. ~ Each box has: price2 (number).\nSay 1.
G0004 ~ Each box has: price two (number).\nSay 1. ~ Each box has: 'price_two' (number).\nSay 1.
G0004 ~ To draw using line two (number):\n1. Say 1. ~ To draw using line2 (number):\n1. Say 1.
G0004 ~ Each number is over limit when it is more than 9.\nSay 1. ~ Each number is large when it is more than 9.\nSay 1.
G0004 ~ Each size three is one of: small or big.\nSay 1. ~ Each 'Size3' is one of: small or big.\nSay 1.
G0004 ~ Each size is one of: top three or big.\nSay 1. ~ Each size is one of: 'Size.Top3' or big.\nSay 1.
G0004 ~ The limit three is 4.\nSay 1. ~ The 'Limit3' is 4.\nSay 1.
G0004 ~ To draw three:\n1. Say 1. ~ To 'draw_3':\n1. Say 1.
G0005 ~ Let the total be 1.\nSay the totl. ~ Let the total be 1.\nSay the total.
G0005 ~ Say the total.\nLet the total be 1. ~ Let the total be 1.\nSay the total.
G0005 ~ If true:\n1. Let the x be 1.\nSay the x. ~ Let the x be 1.\nSay the x.
G0005 ~ To report:\n1. Say the x.\n\nLet the x be 1.\nReport. ~ To report using x (number):\n1. Say the x.\n\nLet the x be 1.\nReport using the x.
G0005 ~ Each blob is big when it is more than 9.\nSay 1. ~ Each number is big when it is more than 9.\nSay 1.
G0005 ~ Each color is one of: red or blue.\nLet the c be red.\nDepending on the c:\n1. If it is red, say 1.\n2. If it is purple, say 2.\n3. Otherwise, say 3. ~ Each color is one of: red, blue or purple.\nLet the c be red.\nDepending on the c:\n1. If it is red, say 1.\n2. If it is purple, say 2.\n3. Otherwise, say 3.
G0005 ~ Each number is hot when it is the number of items in the arguments.\nIf 1 is hot, say 1. ~ If 1 is the number of items in the arguments, say 1.
G0005 ~ Let the limit be 9.\nEach number is big when it is more than the limit.\nIf 10 is big, say 1. ~ The limit is 9.\nEach number is big when it is more than the limit.\nIf 10 is big, say 1.
G0006 ~ # Prices\nSay 1.\n# PRICES\nSay 2. ~ # Prices\nSay 1.\n# Totals\nSay 2.
G0006 ~ Each color is one of: red or blue.\nEach color is one of: green or white.\nSay 1. ~ Each color is one of: red or blue.\nEach shade is one of: green or white.\nSay 1.
G0006 ~ Each color is one of: red or blue.\nEach wine is one of: red or white.\nSay 1. ~ Each color is one of: red or blue.\nEach wine is one of: ruby or white.\nSay 1.
G0006 ~ The fee is 1.\nLet the fee be 2. ~ The fee is 1.\nLet the price be 2.
G0006 ~ To trim using t (text):\n1. Say the t. ~ To cut using t (text):\n1. Say the t.
G0006 ~ To 'main':\n1. Say 1. ~ To begin:\n1. Say 1.
G0006 ~ Each number is one of: odd or even.\nSay 1. ~ Each parity is one of: odd or even.\nSay 1.
G0006 ~ The program gives back number.\nThe program gives back number.\nGive back 1. ~ The program gives back number.\nGive back 1.
G0006 ~ Each state is one of: missing or done.\nSay 1. ~ Each state is one of: absent or done.\nSay 1.
G0006 ~ To rename file using old (text) and new (text):\n1. Say the old.\n\nRename the file "a" to "b". ~ To label file using old (text) and new (text):\n1. Say the old.\n\nLet the c be the outcome of renaming the file "a" to "b".
G0007 ~ If true:\n2. Say 1. ~ If true:\n1. Say 1.
G0007 ~ If true:\nSay 1. ~ If true:\n1. Say 1.
G0007 ~ Say 1:\n1. Say 2. ~ Say 1.\nSay 2.
G0007 ~ Say 1.\nOtherwise, say 2. ~ If true, say 1.\nOtherwise, say 2.
G0007 ~ If true:\n1. If true, say 1.\n2. Otherwise, say 2. ~ If true:\n1. If true, say 1.\n1. Otherwise, say 2.
G0007 ~ If true:\n1. The fee is 1.\n2. Say the fee. ~ The fee is 1.\nIf true:\n1. Say the fee.
G0007 ~ Give back 1. ~ The program gives back number.\nGive back 1.
G0007 ~ If true:\n1. Do nothing.\n2. Say 1. ~ If true:\n1. Say 1.
G0007 ~ To count words:\n1. Say the number of items in the arguments.\n\nCount words. ~ To count words using xs (list of texts):\n1. Say the number of items in the xs.\n\nCount words using the arguments.
G0009 ~ Say 7 divided by 2. ~ Say 7 divided by 2 (the remainder is dropped).
G0009 ~ Let the n be 1.\nSay "Total: " followed by the n. ~ Let the n be 1.\nSay "Total: " followed by the n as text.
G0009 ~ Say "a" plus "b". ~ Say "a" followed by "b".
G0009 ~ Start the s at "a".\nAdd "b" to the s. ~ Start the s at "a".\nSet the s to the s followed by "b".
G0009 ~ Say the number of items in "abc". ~ Say the number of characters in "abc".
G0009 ~ Say the number of characters in (a list of 1 and 2). ~ Say the number of items in (a list of 1 and 2).
G0009 ~ Let the xs (list of texts) be an empty list of numbers. ~ Let the xs (list of texts) be an empty list of texts.
G0009 ~ To check using n (number), giving nothing or failure of text:\n1. If the n is more than 5, give back failure with "big".\n\nCheck using 9. ~ To check using n (number), giving nothing or failure of text:\n1. If the n is more than 5, give back failure with "big".\n\nWork out the outcome of check using 9.
G0009 ~ To half using n (number), giving number or failure of text:\n1. If the n is more than 5, give back failure with "big".\n2. Give back the n.\n\nLet the x be the result of half using 9. ~ To half using n (number), giving number or failure of text:\n1. If the n is more than 5, give back failure with "big".\n2. Give back the n.\n\nLet the x be the outcome of half using 9.
G0009 ~ The program gives back nothing or failure of text.\nTo half using n (number), giving number or failure of text:\n1. If the n is more than 5, give back failure with "big".\n2. Give back the n.\n\nLet the x be the result of half using 3.\nSay the x. ~ The program gives back nothing or failure of text.\nTo half using n (number), giving number or failure of text:\n1. If the n is more than 5, give back failure with "big".\n2. Give back the n.\n\nLet the x be the result of half using 3 (stopping on failure).\nSay the x.
G0009 ~ To check using n (number), giving number or failure of text:\n1. If the n is 9, give back failure with "nine".\n2. Give back the n.\nCheck using 9. ~ To check using n (number), giving number or failure of text:\n1. If the n is 9, give back failure with "nine".\n2. Give back the n.\nWork out the outcome of check using 9.
G0007 ~ Let the x be 1.\nIf the x is 1, depending on the x: if it is 1, say 1; otherwise, say 2. ~ Let the x be 1.\nIf the x is 1:\n1. Depending on the x:\n1.1. If it is 1, say 1.\n1.2. Otherwise, say 2.
G0007 ~ To pick, giving number:\n1. Stop. ~ To pick, giving number:\n1. Give back 1.
G0007 ~ If true, say 1:\n1. Say 2. ~ If true:\n1. Say 1.\n2. Say 2.
G0007 ~ Let the n be 1.\nDepending on the n:\n1. If it is 1, say 1.\n1. Otherwise, say 2. ~ Let the n be 1.\nDepending on the n:\n1. If it is 1, say 1.\n2. Otherwise, say 2.
P0008 ~ function main(out: Stdout) { let a = (((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((1))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))); } ~ function main(out: Stdout) { let b = ((((((((((((((((((((((((((((((((((((((((((((((((((1)))))))))))))))))))))))))))))))))))))))))))))))))); let a = b; }
P0008 ~ Let the b be (((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((1))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))). ~ Let the c be ((((((((((((((((((((((((((((((((((((((((((((((((((1)))))))))))))))))))))))))))))))))))))))))))))))))).\nLet the b be the c.
P0008 ~ function main(out: Stdout) { let a = 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1; } ~ function main(out: Stdout) { let b = 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1; let a = b + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1; }
"#;

pub struct Example {
    pub code: String,
    pub refused: String,
    pub accepted: String,
}

fn example(code: &str, refused: String, accepted: String) -> Example {
    Example {
        code: code.into(),
        refused,
        accepted,
    }
}

pub fn examples() -> Vec<Example> {
    let mut examples: Vec<Example> = EXAMPLES
        .trim()
        .lines()
        .map(|line| {
            let parts: Vec<&str> = line.split(" ~ ").collect();
            let [code, refused, accepted] = parts[..] else {
                panic!("an example is a code and two programs: {line}");
            };
            let program = |text| unescape(text).expect("an example's escapes");
            example(code, program(refused), program(accepted))
        })
        .collect();
    examples.extend(past_a_limit());
    examples
}

fn past_a_limit() -> [Example; 4] {
    let main = |body: String| format!("function main() {{ {body} }}");
    let strict_sum = |first: &str, more: usize| format!("{first}{}", " + 1".repeat(more));
    let sum = |first: &str, more: usize| format!("{first}{}", " plus 1".repeat(more));
    let group = format!("({})", sum("1", 32));
    let eight = |part: &str| [part; 8].join(" plus ");
    [
        example(
            "P0008",
            main(format!("let a = {};", strict_sum("1", 120))),
            main(format!(
                "let b = {}; let a = {};",
                strict_sum("1", 60),
                strict_sum("b", 60)
            )),
        ),
        example(
            "P0008",
            format!("Let the total be {}.", sum("1", 120)),
            format!(
                "Let the part be {}.\nLet the total be {}.",
                sum("1", 60),
                sum("the part", 60)
            ),
        ),
        example(
            "G0010",
            format!("Let the total be {}.", eight(&group)),
            format!(
                "Let the part be {group}.\nLet the total be {}.",
                eight("the part")
            ),
        ),
        example(
            "G0011",
            format!("Let the xs be a list of {}1 and 1.", "1, ".repeat(640)),
            "Start the xs at a list of 1 and 1.\nAdd 1 to the xs.".into(),
        ),
    ]
}
