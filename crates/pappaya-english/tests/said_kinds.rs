use pappaya_english::{Refusal, SourceFile, Where, check, read, say_back};

fn files(text: &str) -> Vec<SourceFile> {
    vec![SourceFile {
        name: "main.pap".to_string(),
        text: text.to_string(),
    }]
}

fn refusals_of(text: &str) -> Vec<Refusal> {
    match check(&files(text)) {
        Ok(_) => Vec::new(),
        Err(refusal) => vec![*refusal],
    }
}

fn line_of(refusal: &Refusal) -> u32 {
    match &refusal.at {
        Where::Sentence(place) => place.line,
        Where::Heading { line, .. } => *line,
    }
}

#[derive(Clone)]
enum Kind {
    Number,
    Text,
    List(Box<Kind>),
    Optional(Box<Kind>),
    Result(Box<Kind>, Box<Kind>),
}

impl Kind {
    fn written(&self) -> String {
        match self {
            Kind::Number => "number".to_string(),
            Kind::Text => "text".to_string(),
            Kind::List(item) => format!("list of {}", item.plural()),
            Kind::Optional(inner) => format!("optional {}", inner.inside()),
            Kind::Result(ok, err) => format!("{} or failure of {}", ok.inside(), err.inside()),
        }
    }

    fn inside(&self) -> String {
        match self {
            Kind::Result(..) => format!("({})", self.written()),
            _ => self.written(),
        }
    }

    fn plural(&self) -> String {
        match self {
            Kind::Number => "numbers".to_string(),
            Kind::Text => "texts".to_string(),
            Kind::List(item) => format!("lists of {}", item.plural()),
            Kind::Optional(inner) => format!("optional {}", inner.plural()),
            Kind::Result(..) => format!("({})", self.written()),
        }
    }
}

fn kinds() -> Vec<Kind> {
    let bases = vec![Kind::Number, Kind::Text];
    let mut out = bases.clone();
    let mut level = bases;
    for _ in 0..2 {
        let below = out.clone();
        let mut next = Vec::new();
        for kind in &level {
            next.push(Kind::List(Box::new(kind.clone())));
            next.push(Kind::Optional(Box::new(kind.clone())));
            for other in &below {
                next.push(Kind::Result(
                    Box::new(kind.clone()),
                    Box::new(other.clone()),
                ));
                next.push(Kind::Result(
                    Box::new(other.clone()),
                    Box::new(kind.clone()),
                ));
            }
        }
        out.extend(next.iter().cloned());
        level = next;
    }
    out
}

#[test]
fn a_kind_a_refusal_names_is_written_as_e5_writes_it_with_results_inside_in_brackets() {
    let mut failures = Vec::new();
    let kinds = kinds();
    for kind in &kinds {
        let text = format!(
            "Let the v (list of {}) be an empty list of decimals.\n",
            kind.plural()
        );
        let wanted = format!(
            "an empty list of decimals is given where a list of {} is wanted",
            kind.plural()
        );
        let got: Vec<String> = refusals_of(&text)
            .iter()
            .map(|r| r.message.clone())
            .collect();
        if got != [wanted.clone()] {
            failures.push(format!("{got:?}, not [{wanted:?}]:\n{text}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(kinds.len(), KINDS, "the kinds");
}

#[test]
fn a_kind_the_say_back_names_is_written_as_e5_writes_it_with_results_inside_in_brackets() {
    let mut failures = Vec::new();
    for kind in &kinds() {
        let text = format!(
            "To show using v ({}):\n1. Do nothing.\nSay \"x\".\n",
            kind.written()
        );
        let wanted = format!("To show using v ({}):", kind.written());
        match read(&files(&text)) {
            Ok(program) => {
                let said = say_back(&program);
                if !said.contains(&wanted) {
                    failures.push(format!("{said:?} does not hold `{wanted}`"));
                }
            }
            Err(refusal) => failures.push(format!("{text} is refused: {:?}", refusal.message)),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const KINDS: usize = 374;

const NOT_KINDS: [&str; 4] = ["blob", "a number", "nubmer", "big blob"];

const KIND_PLACES: [(&str, &str, &str); 5] = [
    ("Let the v ({K}) be 1.\n", "G0003", ""),
    (
        "To show using v ({K}):\n1. Do nothing.\n",
        "G0003",
        ", and changed or taken follow a parameter's kind only when the procedure changes or takes the value",
    ),
    ("To make, giving {K}:\n1. Give back 1.\n", "G0003", ""),
    ("Each {K} is big when it is more than 1.\n", "G0005", ""),
    ("The program gives back {K}.\nSay 1.\n", "G0003", ""),
];

#[test]
fn a_kind_that_does_not_read_is_named_by_its_own_words_wherever_it_is_written() {
    let mut failures = Vec::new();
    let mut tried = 0;
    for (place, code, more) in KIND_PLACES {
        for spelling in NOT_KINDS {
            tried += 1;
            let text = place.replace("{K}", spelling);
            let wanted = format!("`{spelling}` is not a kind exact English knows{more}");
            let first = refusals_of(&text)
                .into_iter()
                .next()
                .map(|r| (r.kind.id(), line_of(&r), r.message));
            if first != Some((code, 1, wanted.clone())) {
                failures.push(format!("{first:?}, not ({code}, 1, {wanted:?}):\n{text}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(tried, 20, "the programs");
}

const OPERANDS: [(&str, &str); 6] = [
    ("5", "a number"),
    ("1.5", "a decimal"),
    ("true", "true or false"),
    ("small", "a size"),
    ("\"abc\"", "text"),
    ("(a list of 1 and 2)", "a list of numbers"),
];

#[test]
fn a_count_says_which_kind_its_phrase_counts_in() {
    let mut failures = Vec::new();
    let mut tried = 0;
    for items in [true, false] {
        let phrase = if items { "items" } else { "characters" };
        for (operand, kind) in OPERANDS {
            tried += 1;
            let text = format!(
                "Each size is one of: small or big.\nSay the number of {phrase} in {operand}.\n"
            );
            let wanted: Vec<(String, String)> = match (items, kind) {
                (true, "a list of numbers") | (false, "text") => Vec::new(),
                (true, "text") => vec![("G0009".into(), "a text has characters, not items".into())],
                (false, "a list of numbers") => {
                    vec![("G0009".into(), "a list has items, not characters".into())]
                }
                (true, _) => vec![(
                    "G0009".into(),
                    format!("only a list has items, and this is {kind}"),
                )],
                (false, _) => vec![(
                    "G0009".into(),
                    format!("only a text has characters, and this is {kind}"),
                )],
            };
            let got: Vec<(String, String)> = refusals_of(&text)
                .into_iter()
                .map(|r| (r.kind.id().to_string(), r.message))
                .collect();
            if got != wanted {
                failures.push(format!("{got:?}, not {wanted:?}:\n{text}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(tried, 12, "the programs");
}
