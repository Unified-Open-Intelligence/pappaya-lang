use pappaya_diag::Code;
use pappaya_english::GCode;
use std::path::Path;

pub(crate) fn requested(path: &Path) -> Option<&str> {
    let name = path.to_str()?;
    let [prefix, digits @ ..] = name.as_bytes() else {
        return None;
    };
    (prefix.is_ascii_uppercase() && digits.len() == 4 && digits.iter().all(u8::is_ascii_digit))
        .then_some(name)
}

pub(crate) fn explanation(id: &str) -> Option<String> {
    let (rule, title, detail) = if let Some(code) = Code::from_id(id) {
        (code.rule(), code.title(), core_detail(code))
    } else {
        let code = GCode::ALL.into_iter().find(|c| c.id() == id)?;
        (code.rule(), code.meaning(), english_detail(code))
    };
    Some(format!("{id} ({rule}) {title}\n{detail}"))
}

fn core_detail(code: Code) -> &'static str {
    match code {
        Code::UnexpectedToken => {
            "The marked word or sign does not fit the grammar at this place. Check it and what stands just before it: a missing closing bracket shows up at the next word, and so does a missing semicolon, except where the message offers to insert `;`. Names of functions and values start with a small letter or `_`, and names of types, options and constants with a capital. The message says what the grammar takes there."
        }
        Code::UnterminatedString => {
            "The text has no closing double quote on the line where it starts. Add the quote there, and write `\\n` for a line break inside the text. A backslash just before a quote makes that quote part of the text, so write `\\\\` for a backslash."
        }
        Code::UnknownCharacter => {
            "The reader cannot use this character here. Outside text, remove a stray sign, an unusual space or an invisible character, and write names with the letters a to z in either case, digits and `_`. Text takes straight double quotes. Inside text, a backslash can start only `\\n`, `\\t`, `\\\"` and `\\\\`."
        }
        Code::ReservedWord => {
            "This word has a fixed job in the language, so it does not fit this place. Where a name belongs, pick another one and use it everywhere. Where a value belongs, an `if` or a `match` gives none: write it as a statement of its own that sets a `var` or returns."
        }
        Code::NumberOutOfRange => {
            "The number is outside the range of its type. An Int lies from -9223372036854775808 to 9223372036854775807, and a Float must be small enough to be finite. Write a number in that range, with any minus sign directly before its digits."
        }
        Code::ReservedForEffects => {
            "The words `once` and `cancellable` are set aside for a later chapter of the language and cannot stand in a program yet, except inside text. Pick another name or leave the word out."
        }
        Code::NestedTooDeeply => {
            "Code can nest up to 100 levels, and so can the round brackets of one English sentence. A chain such as `a + b + c` goes a level deeper with each operator. Take an inner part out: give a value a name of its own, move steps into a function or procedure, or put a deeply nested type in a record."
        }
        Code::CommentNotAllowed => {
            "Pappaya reads every line. Remove the comment and keep notes in a separate document."
        }
        Code::TypeMismatch => {
            "A value has a type that its place does not take, such as an argument, an assigned value, an item of a list or a side of an operator. Change the value, or the type written for its place. Nothing is converted on its own: turn an Int into text with `to_string(n)`, or `n as text` in English. A return gives a value exactly when the function has a result type."
        }
        Code::UnknownName => {
            "No variable or constant with this name exists here. Check the spelling, or introduce the name earlier in the same block or in one around it. A function sees only its own parameters and variables and the constants of the program."
        }
        Code::UnknownFunction => {
            "The call names no function of the program and no built-in function. Check the spelling, or add a function with this name."
        }
        Code::WrongArgumentCount => {
            "The call gives more or fewer values than the function takes. Give one value for each parameter, in the order of the definition."
        }
        Code::UnknownField => {
            "The value has no field of this name. Only a record has fields, and only those in its definition. Check the spelling of the field and the type of the value it is read from."
        }
        Code::UncoveredCase => {
            "Some value has no case in this match. Add a case for each option the message names, or one catch-all case: `_` in strict code, `Otherwise` in English. An Int, a String and any other type without a fixed set of options always need the catch-all."
        }
        Code::UnknownType => {
            "This is not a type the program can use here. Check the spelling against the built-in types and the program's own definitions. `List` and `Option` take one type in square brackets, `Result` takes two, and no other type takes any. Only a struct is built with fields in braces, and only an enum has options after a dot."
        }
        Code::UnknownOption => {
            "The choice has no option of this name. Check the spelling against the definition of the choice, or add the option there."
        }
        Code::WrongOptionValueCount => {
            "The option carries the number of values its definition lists. Give exactly that many when you build it, and write one name or `_` for each in a pattern. An option that carries none has no parentheses."
        }
        Code::RecordFieldMismatch => {
            "A record needs every field of its definition, each given once, and no others. Add the missing fields and remove any extra or repeated ones."
        }
        Code::ConditionNotBool => {
            "The condition of an if or a while must be a Bool. Write a comparison, such as `count > 0`, or another value that is true or false."
        }
        Code::CannotInfer => {
            "Nothing here settles the whole type of this value, as with an empty list or a `None` on its own. Introduce it with its type written, as in `let xs: List[Int] = [];`, and use that name here. In English the kind goes in brackets after the name, as in `Let the x (optional number) be no value.`"
        }
        Code::DuplicateDefinition => {
            "The name is already taken here: by a built-in, by another definition, by a field, option or parameter of the same definition, or by a local still in scope. Pick another name or remove the new definition. To change a variable, assign to it instead of introducing it again."
        }
        Code::ForNeedsList => {
            "A for loop visits the items of a List, and the value given to it is not one. Give it a List: for the characters of a String, that is the result of `chars`. To count, use a while loop, or in English a sentence such as `For each n from 1 to 3, say the n.`"
        }
        Code::BadIndex => {
            "Only a List has items to take by position, and the position must be an Int. Check the types of both. Take part of a String with `substring`, or in English with `the part of`."
        }
        Code::PatternMismatch => {
            "The pattern can never match this value. Use a literal of the value's own type, an option of its own choice, `Some` or `None` for an Option, `Ok` or `Err` for a Result, or the catch-all `_`."
        }
        Code::MissingReturn => {
            "The function has a result type, but some path reaches its end without a return. Return in every branch, or put a return after the last if, match or loop. A path past the end of a loop counts too."
        }
        Code::BadMain => {
            "A program starts at `function main`, whose parameters can only be `Stdin`, `Stdout`, `Stderr`, `Fs` and `List[String]`. Add main if it is missing. Remove any other parameter and work its value out inside main."
        }
        Code::HandleMisused => {
            "A handle, which is a `Stdin`, `Stdout`, `Stderr` or `Fs`, can only be a parameter of a function, passed on to another function by its name. It cannot be stored, returned, compared or part of another type. Give each function that needs the handle a parameter for it, and pass the name alone."
        }
        Code::HandleMode => {
            "A handle parameter takes no `inout` or `sink`, and neither does the `List[String]` parameter of main. Remove the word there and in any call that passes it. To change the arguments, copy them into a var first."
        }
        Code::InputAskedTwice => {
            "The parameters of main ask for one input twice, and the host gives each input once. Keep one parameter of that type and use its name wherever the input is needed."
        }
        Code::ImmutableAssignment => {
            "This value cannot change. Introduce it with `var` instead of `let`, or in English with `Start` instead of `Let`. Anything else that is fixed, such as a parameter without a mode word, a loop item, a name bound by a case or a constant, is first copied into a variable introduced that way."
        }
        Code::ExclusivityViolation => {
            "A variable passed with `inout` can appear nowhere else in the same call and cannot be assigned in the same statement. Split the statement: give the other value, or the result of the call, a name of its own first, then use that name."
        }
        Code::MissingModeMarker => {
            "The parameter is `inout` or `sink`, and the call must say so before the argument, as in `push(inout xs, 1)`. Write the word the definition gives. An `inout` argument must also be a place that can change, such as a var."
        }
        Code::UseAfterSink => {
            "The variable was given away with `sink`, or as a taken argument in English, so it holds no value here. Use it before that call, give the call a copy with a name of its own, or assign the variable a new value first. In a loop, do this before the body ends."
        }
        Code::MisplacedTry => {
            "A `?`, or an English sentence that stops on failure, needs a Result inside a function that returns a Result with the same error type. Remove the `?` from any other value. Otherwise give the function such a result type, or match on the Result and handle the error where it occurs."
        }
        Code::InoutNotMutablePlace => {
            "An `inout` argument, or a changed one in English, must be a place that can change: a var, an `inout` or `sink` parameter, or a field or item of one. Copy the value into a var first, or introduce it in English with `Start`, and pass that name."
        }
        Code::ModeMarkerMismatch => {
            "The word before the argument is not the one its parameter has. Write `inout` only for an `inout` parameter, `sink` only for a `sink` parameter, and no word for any other."
        }
        Code::GlobalMutableState => {
            "Outside functions, a value is a constant: a `let` with one literal, such as a number, a text, true or false. Move a `var` into a function and pass it to the functions that need it. Write a worked-out constant as its result, or work it out inside a function."
        }
        Code::IntegerOverflow => {
            "A whole-number result went past the range of an Int, -9223372036854775808 to 9223372036854775807. Check the numbers before the operation. `checked_add`, `checked_sub` and `checked_mul` give `None` instead of stopping the program."
        }
        Code::IndexOutOfRange => {
            "A position was outside the list, or the ends of a part of a text did not fit it. Positions start at 0, so the last item stands at one less than the length, and the start of a part cannot come after its end. Check against the length first, or use `get`, which gives an Option."
        }
        Code::DivisionByZero => {
            "The divisor was zero when the program ran. Check it before taking a quotient or remainder."
        }
        Code::CallTooDeep => {
            "The program had 10,000 calls open, each made inside the one before, and made one more. Give a function that calls itself a condition that stops it sooner, or use a loop."
        }
        Code::OutputFailed => {
            "The program could not write its output or its result. Check that the program reading it is still running, that the stream is open for writing and that the disk has room."
        }
    }
}

fn english_detail(code: GCode) -> &'static str {
    match code {
        GCode::G0001 => {
            "No form of exact English fits the sentence. Compare it, word by word, with the nearest forms the refusal shows. A call starts with the name of a procedure the program defines. A heading is `#`, one space and a title that starts with a letter. Pappaya has no comments."
        }
        GCode::G0002 => {
            "The sentence can be read in more than one way, and none is chosen. Put round brackets around the parts that belong together, such as conditions joined with both `and` and `or`. Make a note agree with its comparison. Put an if that follows the comma of another if in a numbered step."
        }
        GCode::G0003 => {
            "A part of the sentence does not fit its place, and the message says what is wrong with it or what can stand there. A name in plain words holds no reserved word, such as `result` or `next`, and each of its words begins with a letter. A number has no commas or units, a text closes on its own line, and a list of two or more items has `and` before the last one."
        }
        GCode::G0004 => {
            "A name in plain words holds a number, such as `3` or `three`, or a limit word, such as `most`, `over` or `once`. Choose a name without it, or join the digit to a word, as in `top3`. Any name but an adjective's can also be quoted as strict code writes it, as in `'top_3'`. If the number is a value of its own, put a word such as `plus` before it."
        }
        GCode::G0005 => {
            "Nothing the sentence can use here has this name. Check the spelling, make a value in a sentence above the one that uses it, and add the definition of a missing kind or option. A name made in a step ends with its list of steps, and a procedure does not see the names of the main program. The condition of an adjective can use only `it`, constants, options and other adjectives, so put any other test in an if."
        }
        GCode::G0006 => {
            "The name or title is already taken, or a definition is made twice. Give each chapter a title of its own, where letter case makes no difference. Give the new kind, option, constant, adjective, procedure or value a name that nothing else in the program and nothing built in has, or remove the repeated sentence. A procedure with the name of a sentence form, such as `rename file`, needs another name before that form is used."
        }
        GCode::G0007 => {
            "The sentence, its number or its colon stands where it is not allowed, and the message says which rule it breaks. Statements belong in the main file, and a definition is never a numbered step. Steps count up from 1, with none missing, right under a sentence that ends with a colon, and only an if, an Otherwise, a loop, a `Depending on`, a case or a procedure ends so. An Otherwise follows its if in the same chapter, with the same number when the if is a step, and under a `Depending on` it takes the next number. `Give back` belongs in a procedure with `giving` or a program that gives back a kind, and `Stop` where no value is given back. `Do nothing` stands alone, `Depending on` never follows a comma, and `the arguments` belong to the main program."
        }
        GCode::G0009 => {
            "A value has a kind this phrase does not take, or the sentence drops a remainder or a failure without saying so. `followed by` joins two texts, so write `the n as text` for a whole number. `plus` and `Add` do not join texts, so use `followed by`. `the number of items in` takes a list, `the number of characters in` takes a text, and an empty list needs the kind wanted there. Whole numbers divided need `(the remainder is dropped)`. For a call on its own that can fail, `Work out the outcome of` drops the failure and goes on. `Work out the result of`, with `(stopping on failure)` after the call, stops there and gives the failure back, where the procedure or the program gives back the same failure. As a value, the call needs `the outcome of` before the name, or `(stopping on failure)` after the result."
        }
        GCode::G0010 => {
            "One value can hold up to 256 joining words, such as `plus`, `followed by`, `and` and `or`. Give parts of it names of their own in earlier sentences, then join those names."
        }
        GCode::G0011 => {
            "Reading this sentence takes more than a million steps. Break a long condition or nested phrase into shorter sentences that name its parts. Build a long list by adding items to it in later sentences."
        }
    }
}
