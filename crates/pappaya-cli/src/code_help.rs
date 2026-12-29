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
            "Check the words and punctuation just before the marked place. A missing semicolon or closing bracket can make the next word look wrong."
        }
        Code::UnterminatedString => {
            "Close the text with a double quote. Escape any double quote that belongs inside the text."
        }
        Code::UnknownCharacter => {
            "The reader cannot use this character here. Look for a stray symbol or a typographic quote in place of a straight one."
        }
        Code::ReservedWord => {
            "This word already has a job in the language. Pick another name and change the places that use it."
        }
        Code::NumberOutOfRange => {
            "The written number does not fit its numeric type. Check the sign and the number of digits."
        }
        Code::ReservedForEffects => {
            "This form is set aside for the effects chapter. Use a supported form or pick a different name."
        }
        Code::NestedTooDeeply => {
            "A program can nest up to 100 levels. Give part of the expression a name or move part of the work into a function."
        }
        Code::CommentNotAllowed => {
            "Pappaya reads every line. Remove the comment and keep notes in a separate document."
        }
        Code::TypeMismatch => {
            "The expected type and the supplied value disagree. Check where the value comes from and convert it explicitly if needed."
        }
        Code::UnknownName => {
            "No value with this name is in scope here. Check the spelling and where the name was introduced."
        }
        Code::UnknownFunction => {
            "The call names no available function. Check its spelling and whether the program includes its definition."
        }
        Code::WrongArgumentCount => {
            "Compare the values in this call with the parameters in the definition. Include each required argument exactly once."
        }
        Code::UnknownField => {
            "This value has no field of that name. Check the record type and the spelling of the field."
        }
        Code::UncoveredCase => {
            "A possible value has no matching branch. Handle each missing option before leaving the match."
        }
        Code::UnknownType => {
            "The program has no type with this name. Check the spelling against a built-in type or the type definition."
        }
        Code::UnknownOption => {
            "This option does not belong to the expected choice. Check the choice definition and the value being matched."
        }
        Code::WrongOptionValueCount => {
            "The option carries a fixed number of values. Compare the supplied values with its definition."
        }
        Code::RecordFieldMismatch => {
            "Check the record definition for missing fields, extra fields or a field supplied twice."
        }
        Code::ConditionNotBool => {
            "A condition needs a true or false value. Compare the value with the thing you want to test."
        }
        Code::CannotInfer => {
            "More information is needed to work out the type. State the intended type where you introduce the value."
        }
        Code::DuplicateDefinition => {
            "Two definitions compete for one name. Remove the duplicate or give one definition a new name."
        }
        Code::ForNeedsList => {
            "A for loop visits the items of a list. Check that the expression after in produces a list."
        }
        Code::BadIndex => {
            "Check the value being indexed and the type of the index. A list needs a whole number for its index."
        }
        Code::PatternMismatch => {
            "The pattern cannot describe this value. Compare it with the type and structure of the value being matched."
        }
        Code::MissingReturn => {
            "A path reaches the end of the function without a result. Check both branches of each condition."
        }
        Code::BadMain => {
            "Provide a main function and use only the inputs the host can supply as its parameters."
        }
        Code::HandleMisused => {
            "Pass a handle by its parameter name. A handle cannot be stored as an ordinary value."
        }
        Code::HandleMode => {
            "Remove the mode word from the handle or the list of command arguments that main receives."
        }
        Code::InputAskedTwice => {
            "The entry point asks for the same input more than once. Keep one parameter and use its name wherever needed."
        }
        Code::ImmutableAssignment => {
            "This value was fixed when it was introduced. Introduce a new value or declare a variable that can change."
        }
        Code::ExclusivityViolation => {
            "Two uses overlap while one needs exclusive access. Separate the operations so the first finishes before the next starts."
        }
        Code::MissingModeMarker => {
            "The parameter expects a marked argument. Use the mode shown in the function definition."
        }
        Code::UseAfterSink => {
            "An earlier operation took this value. Do the remaining work before handing it over or supply a fresh value."
        }
        Code::MisplacedTry => {
            "The enclosing function must be able to return this error. Check the result types or handle the error where it occurs."
        }
        Code::InoutNotMutablePlace => {
            "This argument must name a place the function can change. Store the value in a mutable variable first."
        }
        Code::ModeMarkerMismatch => {
            "The argument mode differs from its parameter. Check the mode at the same position in the definition."
        }
        Code::GlobalMutableState => {
            "Keep changing data inside a function and pass it to the functions that need it."
        }
        Code::IntegerOverflow => {
            "The result did not fit in a whole number. Check the operands before this operation or handle overflow explicitly."
        }
        Code::IndexOutOfRange => {
            "This position was outside the list at run time. Check its current length before accessing an item."
        }
        Code::DivisionByZero => {
            "The divisor was zero when the program ran. Check it before taking a quotient or remainder."
        }
        Code::CallTooDeep => {
            "The program tried to enter call 10,001. Check the stopping condition of a recursive call or use a loop."
        }
        Code::OutputFailed => {
            "The program could not write its output. Check whether the receiving process closed the stream or the destination is full."
        }
    }
}

fn english_detail(code: GCode) -> &'static str {
    match code {
        GCode::G0001 => {
            "The reader could not match the sentence to a known form. Compare the fixed words and punctuation with a working example."
        }
        GCode::G0002 => {
            "The reader found two ways to understand the sentence. Group the intended value or choose a name that separates the readings."
        }
        GCode::G0003 => {
            "This part of the sentence cannot fill the expected place. Check its form and the values introduced earlier."
        }
        GCode::G0004 => {
            "A word that marks a number or a boundary interrupts the name. Quote the name or choose a shorter one."
        }
        GCode::G0005 => {
            "The sentence uses a name the reader cannot find here. Check the spelling against the sentence that introduced it."
        }
        GCode::G0006 => {
            "Two sentences introduce the same name. Change one name and its uses or remove the repeated definition."
        }
        GCode::G0007 => {
            "The reader recognizes the sentence but cannot use it here. Check its heading, step number and surrounding sentences."
        }
        GCode::G0009 => {
            "The value has a different kind from the one this sentence needs. State the conversion explicitly."
        }
        GCode::G0010 => {
            "One value can contain up to 256 binary operators. Give intermediate results names and use them in a shorter sentence."
        }
        GCode::G0011 => {
            "Reading this sentence needs more than a million steps. Break long lists or nested phrases into shorter sentences."
        }
    }
}
