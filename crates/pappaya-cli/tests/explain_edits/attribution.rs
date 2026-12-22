use super::Reading;
use pappaya_english::{Origins, Said};
use pappaya_interp::Abort;

pub(super) fn rendered(abort: &Abort, owner: &Said) -> String {
    let p = &owner.place;
    let title = p
        .chapter
        .as_ref()
        .map_or_else(|| p.file.clone(), |name| format!("chapter {name}"));
    format!(
        "{} ({}) at {title}, sentence {} ({}:{}:{}): {}\n  {}\n\n",
        abort.code.id(),
        abort.code.rule(),
        p.number,
        p.file,
        p.line,
        p.col,
        owner.sentence,
        abort.reason.in_english()
    )
}

fn owns(operation: &str, sentence: &str) -> bool {
    let saying = |s: &str| {
        ["Say ", "Print ", "Show "]
            .iter()
            .any(|verb| sentence.strip_prefix(verb) == Some(s))
    };
    match operation {
        "1" => saying("the item at position 1 in the xs."),
        "2" => sentence == "Give back the item at position 2 in the scores (counting from 0).",
        "3" => {
            saying("the item at position 3 in (a list of 10, 20 and 30).")
                || saying("the item at position 3 in the prices.")
        }
        "(10 / 0)" => saying("10 divided by 0 (the remainder is dropped)."),
        "(7 / 0)" => {
            saying("7 divided by 0 (the remainder is dropped).")
                || sentence
                    == "If the number of items in the arguments is 0, say 7 divided by 0 (the remainder is dropped)."
        }
        "(1 / 0)" => {
            saying("1 divided by 0 (the remainder is dropped).")
                || sentence
                    == "While true is true, let the x be 1 divided by 0 (the remainder is dropped)."
        }
        "(12 / shares)" => {
            sentence == "Give back 12 divided by the shares (the remainder is dropped)."
        }
        "(n * i)" => ["Say", "Print", "Show"].iter().any(|verb| {
            sentence
                == format!(
                    "1.1.2. {verb} the factors followed by \" = \" followed by (n times i) as text."
                )
        }),
        "(largest + 1)" => sentence == "Give back the largest plus 1.",
        "abs((-9223372036854775807 - 1))" => ["result", "outcome"].iter().any(|noun| {
            sentence == format!("Give back the {noun} of abs using (-9223372036854775807 minus 1).")
        }),
        "depth((n + 1))" => ["result", "outcome"].iter().any(|noun| {
            sentence == format!("1. Give back the {noun} of depth using (the n plus 1).")
        }),
        _ => false,
    }
}

impl Reading {
    pub(super) fn attribution(&self, abort: &Abort) -> Said {
        let origins = Origins::read(&self.source);
        let said = origins
            .of(abort.span)
            .expect("no attribution for the failing operation");
        assert_eq!(self.strict.origins.of(abort.span), Some(said));
        let place = &said.place;
        let file = self
            .source
            .iter()
            .find(|file| file.name == place.file)
            .expect("real source path");
        let (end_line, end_col) = origins.end_of(place).unwrap();
        assert_eq!(self.strict.origins.end_of(place), Some((end_line, end_col)));
        assert_eq!(
            end_line, place.line,
            "multi-line attribution needs independent validation"
        );
        assert!(end_col > place.col && place.col > 0);
        let line = file.text.lines().nth(place.line as usize - 1).unwrap();
        assert!(line.chars().count() + 1 >= end_col as usize);
        let quote: String = line
            .chars()
            .skip((place.col - 1) as usize)
            .take((end_col - place.col) as usize)
            .collect();
        assert_eq!(quote, said.sentence, "unverified quotation");
        let span = abort.span;
        assert_eq!(span.line, span.end_line);
        let strict_line = self
            .strict
            .text
            .lines()
            .nth(span.line as usize - 1)
            .unwrap();
        assert!(span.col > 0 && span.end_col > span.col);
        assert!(strict_line.chars().count() + 1 >= span.end_col as usize);
        let operation: String = strict_line
            .chars()
            .skip(span.col as usize - 1)
            .take((span.end_col - span.col) as usize)
            .collect();
        let matching: Vec<_> = origins
            .said()
            .iter()
            .filter(|candidate| owns(&operation, &candidate.sentence))
            .collect();
        assert_eq!(
            matching,
            [said],
            "ambiguous or unknown source of {operation:?}"
        );
        assert_eq!(abort.code.id(), abort.reason.code().id);
        assert_eq!(abort.code.rule(), abort.reason.code().rule);
        said.clone()
    }
}

#[test]
fn mentioning_an_operation_in_user_text_does_not_establish_ownership() {
    assert!(!owns("1", "Say \"the item at position 1 in the xs\"."));
    assert!(!owns("1", "Say the item at position 1 in the ys."));
    assert!(!owns("unknown", "Say the item at position 1 in the xs."));
}
