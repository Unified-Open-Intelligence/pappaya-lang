use std::thread;

use pappaya_english::{SourceFile, Where, read};

const PAST_THE_LIMIT: usize = 101;
const MAIN_THREAD_STACK: usize = 8 << 20;

const PLACES: [(&str, &str, usize); 11] = [
    ("a Let", "Say \"ok\".\nLet the xs ({K}) be no value.\n", 2),
    (
        "a Let in a step",
        "Say \"ok\".\nIf true:\n1. Say \"in\".\n2. Let the xs ({K}) be no value.\n",
        4,
    ),
    (
        "a Let in a procedure",
        "Say \"ok\".\nTo make:\n1. Say \"a\".\n2. Let the xs ({K}) be no value.\n",
        4,
    ),
    (
        "a parameter",
        "Say \"ok\".\nTo inspect using x ({K}):\n1. Do nothing.\n",
        2,
    ),
    (
        "a procedure's result",
        "Say \"ok\".\nTo make, giving {K}:\n1. Give back no value.\n",
        2,
    ),
    (
        "the program's result",
        "Say \"ok\".\nThe program gives back nothing or failure of {K}.\n",
        2,
    ),
    ("a field", "Say \"ok\".\nEach box has: size ({K}).\n", 2),
    (
        "an option's value",
        "Say \"ok\".\nEach reply is one of: spoken ({K}) or silent.\n",
        2,
    ),
    (
        "a failure kind",
        "Say \"ok\".\nLet the xs (number or failure of {K}) be success with 1.\n",
        2,
    ),
    (
        "an empty list",
        "Say \"ok\".\nLet the xs be an empty list of {KS}.\nSay the number of items in the xs.\n",
        2,
    ),
    (
        "a list kind",
        "Say \"ok\".\nLet the xs (list of {KS}) be an empty list.\nSay the number of items in the xs.\n",
        2,
    ),
];

fn program(template: &str, depth: usize) -> Vec<SourceFile> {
    let optional = "optional ".repeat(depth);
    vec![SourceFile {
        name: "main.pap".to_string(),
        text: template
            .replace("{KS}", &format!("{optional}numbers"))
            .replace("{K}", &format!("{optional}number")),
    }]
}

fn refusals_of(files: &[SourceFile]) -> Vec<(&'static str, Option<usize>)> {
    match read(files) {
        Ok(_) => Vec::new(),
        Err(refusal) => [refusal]
            .iter()
            .map(|refusal| {
                let sentence = match &refusal.at {
                    Where::Sentence(place) => Some(place.number),
                    Where::Heading { .. } => None,
                };
                (refusal.kind.id(), sentence)
            })
            .collect(),
    }
}

fn on_a_main_thread_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    thread::Builder::new()
        .stack_size(MAIN_THREAD_STACK)
        .spawn(work)
        .expect("a thread with the stack the CLI's main thread has")
        .join()
        .expect("the reading finishes")
}

#[test]
fn a_kind_nested_past_the_limit_is_refused_at_the_sentence_that_writes_it_wherever_it_is_written() {
    let failures = on_a_main_thread_stack(|| {
        let mut failures = Vec::new();
        for (place, template, sentence) in PLACES {
            let shallow = refusals_of(&program(template, 1));
            if !shallow.is_empty() {
                failures.push(format!("{place}, one deep: refused {shallow:?}"));
            }
            let deep = refusals_of(&program(template, PAST_THE_LIMIT));
            if deep != [("P0008", Some(sentence))] {
                failures.push(format!(
                    "{place}, {PAST_THE_LIMIT} deep: {deep:?}, not P0008 at sentence {sentence}"
                ));
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
