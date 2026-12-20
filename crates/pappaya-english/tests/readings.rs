mod common;

use std::fs;

use common::{cases_dir, written_english};
use pappaya_english::{GCode, Kind, SourceFile, canonical, check, check_all, read};
use pappaya_syntax::parse;

const MORE_THAN_ONE_MEANING: &str = "this sentence has more than one meaning";

struct Listed {
    name: String,
    file: SourceFile,
    heading: String,
    sentence: String,
    readings: Vec<String>,
}

fn blocks_with_readings(expect: &str) -> Vec<(String, Vec<String>)> {
    let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
    for line in expect.lines() {
        if let Some(heading) = line.strip_prefix("diagnostic: ") {
            blocks.push((heading.to_string(), Vec::new()));
        } else if let (Some(reading), Some((_, readings))) =
            (line.strip_prefix("reading: "), blocks.last_mut())
        {
            readings.push(reading.to_string());
        }
    }
    blocks.retain(|(_, readings)| !readings.is_empty());
    blocks
}

fn listed_cases() -> Vec<Listed> {
    let mut out = Vec::new();
    let mut names: Vec<String> = fs::read_dir(cases_dir())
        .expect("the cases folder")
        .filter_map(|entry| {
            let found = entry.expect("an entry").path();
            (found.extension()? == "expect")
                .then(|| found.file_stem()?.to_str().map(String::from))?
        })
        .collect();
    names.sort();
    for name in names {
        let expect = fs::read_to_string(cases_dir().join(format!("{name}.expect")))
            .expect("a readable case");
        let blocks = blocks_with_readings(&expect);
        if blocks.is_empty() {
            continue;
        }
        let files =
            written_english(&name).expect("a case that lists readings is written in English");
        let [file] = files.as_slice() else {
            panic!("{name}: a case that lists readings is one file");
        };
        for (heading, readings) in blocks {
            let (_, sentence) = heading
                .split_once("): ")
                .expect("a heading names its sentence");
            out.push(Listed {
                name: name.clone(),
                file: file.clone(),
                sentence: sentence.to_string(),
                heading,
                readings,
            });
        }
    }
    out
}

fn put_back(listed: &Listed, reading: &str) -> Vec<SourceFile> {
    assert_eq!(
        listed.file.text.matches(&listed.sentence).count(),
        1,
        "{}: the refused sentence is written once, as its heading quotes it",
        listed.name
    );
    vec![SourceFile {
        name: listed.file.name.clone(),
        text: listed.file.text.replacen(&listed.sentence, reading, 1),
    }]
}

fn strict(text: &str) -> String {
    canonical(&parse(text).expect("hand-written strict code parses"))
}

const REFUSED_ELSEWHERE: [(&str, &str, &str); 3] = [
    (
        "e11-case-with-two-meanings-binding-an-option-name",
        "G0006",
        "e11-case-with-two-meanings-binding-an-option-name.pap, sentence 4 (e11-case-with-two-meanings-binding-an-option-name.pap:5:1)",
    ),
    (
        "e11-otherwise-with-two-meanings-after-no-if",
        "G0007",
        "e11-otherwise-with-two-meanings-after-no-if.pap, sentence 3 (e11-otherwise-with-two-meanings-after-no-if.pap:3:1)",
    ),
    (
        "e11-sentence-with-two-meanings-owning-steps",
        "G0005",
        "e11-sentence-with-two-meanings-owning-steps.pap, sentence 2 (e11-sentence-with-two-meanings-owning-steps.pap:2:1)",
    ),
];

fn refused_elsewhere(name: &str) -> Option<(&'static str, &'static str)> {
    REFUSED_ELSEWHERE
        .iter()
        .find(|(case, ..)| *case == name)
        .map(|(_, code, at)| (*code, *at))
}

#[test]
fn every_listed_reading_put_in_its_sentences_place_has_that_one_meaning() {
    let cases = listed_cases();
    assert_eq!(cases.len(), 15);
    let mut refused_cases = 0;
    for listed in &cases {
        let refused = check_all(std::slice::from_ref(&listed.file))
            .err()
            .expect("a case that lists readings is refused");
        let place = refused
            .refusals
            .iter()
            .find(|refusal| refusal.heading() == listed.heading)
            .map(|refusal| refusal.at.clone())
            .unwrap_or_else(|| panic!("{}: no refusal `{}`", listed.name, listed.heading));
        let wanted_refusal = refused_elsewhere(&listed.name);
        refused_cases += usize::from(wanted_refusal.is_some());
        let mut mapped = Vec::new();
        for reading in &listed.readings {
            let files = put_back(listed, reading);
            if let Err(left) = check_all(&files) {
                let still = left.refusals.iter().any(|refusal| {
                    refusal.at == place && matches!(refusal.kind, Kind::English(GCode::G0002))
                });
                assert!(
                    !still,
                    "{}: `{reading}` still has more than one meaning",
                    listed.name
                );
            }
            match read(&files) {
                Ok(program) => {
                    assert_eq!(wanted_refusal, None, "{}: `{reading}` maps", listed.name);
                    mapped.push(canonical(&program));
                }
                Err(refusal) => assert_eq!(
                    Some((refusal.kind.id(), refusal.at.to_string().as_str())),
                    wanted_refusal,
                    "{}: `{reading}` does not map",
                    listed.name
                ),
            }
        }
        let mut distinct = mapped.clone();
        distinct.sort();
        distinct.dedup();
        assert_eq!(
            distinct.len(),
            mapped.len(),
            "{}: two readings map to one program",
            listed.name
        );
    }
    assert_eq!(
        refused_cases,
        REFUSED_ELSEWHERE.len(),
        "the cases refused elsewhere"
    );
}

#[test]
fn the_three_required_readings_put_back_map_to_their_own_strict_code() {
    let wanted: [(&str, [&str; 2]); 3] = [
        (
            "e11-two-readings-listed",
            [
                "function main(out_0: Stdout) { if (true and true) or false { print(out_0, to_string(1)); } }",
                "function main(out_0: Stdout) { if true and (true or false) { print(out_0, to_string(1)); } }",
            ],
        ),
        (
            "e11-two-readings-keep-their-action",
            [
                "function main(out_0: Stdout) { if (true and true) or false { while false { print(out_0, to_string(1)); } } }",
                "function main(out_0: Stdout) { if true and (true or false) { while false { print(out_0, to_string(1)); } } }",
            ],
        ),
        (
            "e11-two-readings-of-a-step-alone",
            [
                "function main() { if true { let v = (true and true) or false; } }",
                "function main() { if true { let v = true and (true or false); } }",
            ],
        ),
    ];
    let cases = listed_cases();
    for (name, programs) in wanted {
        let listed = cases
            .iter()
            .find(|listed| listed.name == name)
            .unwrap_or_else(|| panic!("{name} lists its readings"));
        assert_eq!(listed.readings.len(), programs.len(), "{name}");
        for (reading, program) in listed.readings.iter().zip(programs) {
            let files = put_back(listed, reading);
            check(&files)
                .unwrap_or_else(|refusal| panic!("{name}: `{reading}` is refused: {refusal}"));
            let mapped = read(&files).expect("a checked program maps");
            assert_eq!(canonical(&mapped), strict(program), "{name}: `{reading}`");
        }
    }
}

fn refused_readings(text: &str) -> (String, Vec<String>) {
    let files = vec![SourceFile {
        name: "main.pap".to_string(),
        text: text.to_string(),
    }];
    let refusal = check(&files).err().expect("refused");
    assert!(matches!(refusal.kind, Kind::English(GCode::G0002)));
    assert_eq!(refusal.message, MORE_THAN_ONE_MEANING);
    (refusal.sentence.clone(), refusal.readings.clone())
}

#[test]
fn a_reading_whose_text_a_terminal_would_show_otherwise_is_not_listed() {
    let (sentence, readings) = refused_readings("If true and true or false, say \"a\u{7}b\".\n");
    assert_eq!(sentence, "If true and true or false, say \"a\u{7}b\".");
    assert!(readings.is_empty(), "{readings:?}");
    let (_, readings) = refused_readings("If true and true or false, say \"a\u{2028}b\".\n");
    assert!(readings.is_empty(), "{readings:?}");
    let (_, readings) = refused_readings("If true and true or false, say \"a\tb\".\n");
    assert_eq!(
        readings,
        [
            "If (true and true) or false, say \"a\tb\".",
            "If true and (true or false), say \"a\tb\"."
        ]
    );
}
