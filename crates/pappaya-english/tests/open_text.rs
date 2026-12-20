mod common;

use std::fs;

use common::{cases_dir, written_english};
use pappaya_english::{SourceFile, Where, read};

const LINE_ENDS_TRIED: [&str; 2] = ["\n", "\n\n"];
const DIAGNOSTIC: &str = "diagnostic: ";

const MALFORMED: &str = "1,234,567";

fn texts(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut open = None;
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        match open {
            Some(start) => {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    found.push((start, at + 1));
                    open = None;
                }
            }
            None if c == '"' => open = Some(at),
            None => {}
        }
    }
    found
}

fn case_names() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(cases_dir())
        .expect("the cases folder")
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.strip_suffix(".expect").map(str::to_string)
        })
        .collect();
    names.sort();
    names
}

fn expected_diagnostic(name: &str) -> Option<String> {
    fs::read_to_string(cases_dir().join(format!("{name}.expect")))
        .expect("the case's expectation")
        .lines()
        .find_map(|line| line.strip_prefix(DIAGNOSTIC))
        .map(str::to_string)
}

fn untried_unexplained(programs: &[(String, Vec<SourceFile>)]) -> Vec<String> {
    case_names()
        .into_iter()
        .filter(|name| !programs.iter().any(|(tried, _)| tried == name))
        .filter(|name| {
            written_english(name).is_some_and(|files| {
                read(&files).map_or_else(
                    |refusal| Some(refusal.heading()) != expected_diagnostic(name),
                    |_| true,
                )
            })
        })
        .collect()
}

fn accepted_programs() -> Vec<(String, Vec<SourceFile>)> {
    case_names()
        .into_iter()
        .filter_map(|name| {
            let files = written_english(&name)?;
            read(&files).is_ok().then_some((name, files))
        })
        .collect()
}

type Seen = (&'static str, String, Option<String>, usize);

fn refusals_of(files: &[SourceFile]) -> Vec<(Seen, String)> {
    match read(files) {
        Ok(_) => Vec::new(),
        Err(refusal) => [refusal]
            .iter()
            .map(|r| {
                let place = match &r.at {
                    Where::Sentence(place) => {
                        (place.file.clone(), place.chapter.clone(), place.number)
                    }
                    Where::Heading { .. } => (String::new(), None, 0),
                };
                ((r.kind.id(), place.0, place.1, place.2), r.heading())
            })
            .collect(),
    }
}

fn replaced(
    files: &[SourceFile],
    index: usize,
    from: usize,
    to: usize,
    with: &str,
) -> Vec<SourceFile> {
    let mut out = files.to_vec();
    let text = &files[index].text;
    out[index].text = format!("{}{with}{}", &text[..from], &text[to..]);
    out
}

#[test]
fn a_line_end_inside_any_text_is_refused_like_any_other_malformed_term() {
    let mut tried = 0;
    let mut texts_seen = 0;
    let mut failures = Vec::new();
    let programs = accepted_programs();
    assert_eq!(
        untried_unexplained(&programs),
        Vec::<String>::new(),
        "written cases left untried that read does not refuse as their expectation says"
    );
    assert!(
        programs
            .iter()
            .any(|(name, _)| expected_diagnostic(name).is_some()),
        "no case that read accepts and the checker refuses is tried"
    );
    for (name, files) in programs {
        for (index, file) in files.iter().enumerate() {
            let found = texts(&file.text);
            texts_seen += found.len();
            for ((from, to), line_ends) in found
                .into_iter()
                .flat_map(|text| LINE_ENDS_TRIED.map(|line_ends| (text, line_ends)))
            {
                tried += 1;
                let quoted = &file.text[from..to];
                let broken = replaced(&files, index, from + 1, from + 1, line_ends);
                let other = replaced(&files, index, from, to, MALFORMED);
                let got = refusals_of(&broken);
                let like = refusals_of(&other);
                let inner = quoted[1..].trim_start_matches([' ', '\t']);
                let heading = like
                    .first()
                    .map(|(_, heading)| heading.replacen(MALFORMED, &format!("\" {inner}"), 1));
                let same_places = got
                    .iter()
                    .map(|(seen, _)| seen)
                    .eq(like.iter().map(|(seen, _)| seen));
                let refused_there = like.first().is_some_and(|((code, ..), heading)| {
                    *code == "G0003" && heading.contains(MALFORMED)
                });
                if !refused_there || !same_places || got.first().map(|(_, h)| h) != heading.as_ref()
                {
                    failures.push(format!(
                        "{name}, {} at byte {from}, {line_ends:?} put in {quoted}:\n  got  {got:?}\n  like {like:?}",
                        file.name
                    ));
                }
            }
        }
    }
    assert!(texts_seen > 0, "the tried cases hold no text");
    assert_eq!(tried, texts_seen * LINE_ENDS_TRIED.len(), "the tries");
    assert!(
        failures.is_empty(),
        "{}\n{} of {tried} tries",
        failures.join("\n"),
        failures.len()
    );
}
