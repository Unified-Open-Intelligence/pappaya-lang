const REWRITE_WORDS: [&str; 3] = ["instead", "as in ", "write `"];

const IMPERATIVES: [&str; 25] = [
    "add", "begin", "change", "check", "close", "delete", "drop", "end", "give", "keep", "leave",
    "make", "move", "name", "pass", "put", "remove", "rename", "replace", "set", "split", "try",
    "turn", "use", "write",
];

const CLAUSE_STARTS: [&str; 9] = [
    ": ", "; ", ", so ", " so ", ", or ", " or ", ", then ", ", and ", " and ",
];

fn clauses(text: &str) -> Vec<&str> {
    let mut cuts = vec![0];
    for start in CLAUSE_STARTS {
        cuts.extend(text.match_indices(start).map(|(at, _)| at + start.len()));
    }
    cuts.sort_unstable();
    cuts.into_iter().map(|at| &text[at..]).collect()
}

pub fn rewrite_words_in(text: &str) -> Vec<String> {
    let mut found: Vec<String> = REWRITE_WORDS
        .iter()
        .filter(|word| text.to_lowercase().contains(*word))
        .map(|word| format!("the words `{word}`"))
        .collect();
    let forms_start = text.starts_with(|c: char| c.is_uppercase());
    for clause in clauses(text).into_iter().skip(usize::from(forms_start)) {
        let first = clause
            .split(|c: char| !c.is_alphabetic())
            .next()
            .unwrap_or("");
        if IMPERATIVES.contains(&first) && clause[first.len()..].starts_with(' ') {
            found.push(format!(
                "the fix `{}`",
                clause.split([',', ':', ';']).next().unwrap_or(clause)
            ));
        }
    }
    found
}
