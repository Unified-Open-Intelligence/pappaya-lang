mod common;
mod rewrites;

use std::fs;

use common::{cases_dir, written_english};
use pappaya_english::{Refusal, SourceFile, check};
use rewrites::rewrite_words_in;

fn quoted_spans(message: &str, mark: char) -> Vec<String> {
    message
        .split(mark)
        .enumerate()
        .filter(|(at, _)| at % 2 == 1)
        .map(|(_, span)| span.to_string())
        .collect()
}

fn single_quoted_names(message: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = message;
    while let Some(open) = rest.find('\'') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('\'') else { break };
        let at_word_start = open == 0 || !rest[..open].ends_with(|c: char| c.is_alphanumeric());
        if at_word_start {
            out.push(after[..close].to_string());
            rest = &after[close + 1..];
        } else {
            rest = after;
        }
    }
    out
}

fn without_spaces(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn rewrites_in(refusal: &Refusal) -> Vec<String> {
    let mut found = Vec::new();
    let message = refusal.message.as_str();
    let sentence = without_spaces(&refusal.sentence.to_lowercase());
    let fix = without_spaces(&refusal.fix.clone().unwrap_or_default().to_lowercase());
    found.extend(rewrite_words_in(message));
    for span in quoted_spans(message, '`') {
        let span_words = without_spaces(&span.to_lowercase());
        if !sentence.contains(&span_words) && !fix.contains(&span_words) {
            found.push(format!(
                "`{span}`, which neither the sentence nor its fix holds"
            ));
        }
    }
    for name in single_quoted_names(message) {
        if !sentence.contains(&without_spaces(&format!("'{}'", name.to_lowercase()))) {
            found.push(format!("'{name}', which the sentence does not hold"));
        }
    }
    found
}

fn refuse_cases() -> Vec<(String, Vec<SourceFile>)> {
    let mut names: Vec<String> = fs::read_dir(cases_dir())
        .expect("the cases folder")
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.strip_suffix(".expect").map(str::to_string)
        })
        .collect();
    names.sort();
    names
        .into_iter()
        .filter_map(|name| written_english(&name).map(|files| (name, files)))
        .collect()
}

#[test]
fn no_refusal_proposes_a_rewrite() {
    let mut refusals_read = 0;
    let mut problems = Vec::new();
    for (name, files) in refuse_cases() {
        if let Err(refusal) = check(&files) {
            refusals_read += 1;
            let found = rewrites_in(&refusal);
            if !found.is_empty() {
                problems.push(format!(
                    "{name}: {}\n  {}\n  proposes {}",
                    refusal.heading(),
                    refusal.message,
                    found.join("; ")
                ));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{}\n{} refusals",
        problems.join("\n"),
        problems.len()
    );
    assert!(
        refusals_read >= FEWEST_REFUSALS,
        "only {refusals_read} refusals read"
    );
}

const FEWEST_REFUSALS: usize = 150;
