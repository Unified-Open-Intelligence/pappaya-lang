mod command;
mod root;
pub mod spec_part;

use pappaya_cli::conformance::spec_rules;
use spec_part::{rendered, sections};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn chapter(name: &str) -> String {
    let chapter_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../spec")
        .join(name);
    std::fs::read_to_string(&chapter_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", chapter_path.display()))
}

fn spec_text() -> String {
    chapter("pappaya-v0.md")
}

const SPEC_BUDGET_TOKENS: usize = 30_000;
const CHARACTERS_PER_TOKEN: usize = 4;
const EDITIONS_DOCUMENT: &str = "editions-v0.md";
const EDITIONS_PARTS: [&str; 2] = ["Editions", "Upgrades"];
const NAMING_HEADINGS: [&str; 3] = ["Limits", "Editions and upgrades", "Diagnostic codes"];
const NAMING_SENTENCE: &str = "The edition policy, and what an upgrade does to an approved, locked program and to a durable run's journal, are specified in `spec/editions-v0.md`.";

fn titles(text: &str) -> Vec<String> {
    sections(text).into_iter().map(|(title, _)| title).collect()
}

fn names_the_editions_document(core: &str) -> bool {
    let placed = titles(core)
        .windows(NAMING_HEADINGS.len())
        .any(|headings| headings == NAMING_HEADINGS);
    let naming: Vec<&str> = sections(core)
        .into_iter()
        .filter(|(title, _)| title == NAMING_HEADINGS[1])
        .map(|(_, section)| section)
        .collect();
    let [section] = naming.as_slice() else {
        return false;
    };
    let shown = rendered(section);
    placed && shown.paragraphs == [NAMING_SENTENCE] && shown.html.is_empty()
}

fn holds_the_editions_and_upgrades_parts(editions: &str) -> bool {
    titles(editions) == EDITIONS_PARTS
}

#[test]
fn core_and_english_chapters_together_fit_budget() {
    let characters = spec_text().chars().count() + chapter("english-v0.md").chars().count();
    let budget = SPEC_BUDGET_TOKENS * CHARACTERS_PER_TOKEN;
    assert!(
        characters < budget,
        "the core and English chapters have {characters} characters together; the budget is {SPEC_BUDGET_TOKENS} tokens = {budget} characters"
    );
}

#[test]
fn the_core_chapter_names_the_editions_document_where_its_parts_were() {
    let core = spec_text();
    assert!(names_the_editions_document(&core));
    let section = format!("## {}\n\n{NAMING_SENTENCE}\n\n", NAMING_HEADINGS[1]);
    let next = format!("## {}\n", NAMING_HEADINGS[2]);
    let replaced = |from: &str, to: &str| core.replacen(from, to, 1);
    let unnamed = [
        ("the sentence dropped", replaced(NAMING_SENTENCE, "")),
        (
            "the heading renamed",
            replaced(
                &section,
                &section.replacen(NAMING_HEADINGS[1], "Versions", 1),
            ),
        ),
        (
            "the section hidden in an HTML comment, the next heading shown again",
            replaced(
                &format!("{section}{next}"),
                &format!("<!--\n{section}{next}-->\n\n{next}"),
            ),
        ),
        (
            "the section moved into a code block, the next heading shown again",
            replaced(
                &format!("{section}{next}"),
                &format!("```\n{section}{next}```\n\n{next}"),
            ),
        ),
        (
            "the sentence hidden in an HTML comment",
            replaced(NAMING_SENTENCE, &format!("<!-- {NAMING_SENTENCE} -->")),
        ),
        (
            "the sentence moved into a code block",
            replaced(NAMING_SENTENCE, &format!("```\n{NAMING_SENTENCE}\n```")),
        ),
        (
            "a second paragraph added",
            replaced(
                &section,
                &format!("{section}Editions do not freeze the say-back.\n\n"),
            ),
        ),
    ];
    for (name, mutant) in unnamed {
        assert_ne!(mutant, core, "{name} changed nothing");
        assert!(
            !names_the_editions_document(&mutant),
            "the guard misses: {name}"
        );
    }
}

#[test]
fn the_editions_document_holds_the_editions_and_upgrades_parts() {
    let editions = chapter(EDITIONS_DOCUMENT);
    assert!(holds_the_editions_and_upgrades_parts(&editions));
    let upgrades = format!("## {}\n", EDITIONS_PARTS[1]);
    let hidden = editions.replacen(&upgrades, &format!("<!-- {} -->\n", upgrades.trim_end()), 1);
    assert_ne!(hidden, editions);
    assert!(!holds_the_editions_and_upgrades_parts(&hidden));
}

#[test]
fn spec_rule_set_is_exact() {
    let ids = spec_rules(&spec_text());
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for id in &ids {
        *counts.entry(id.as_str()).or_default() += 1;
    }
    let want = [
        "S1", "S2", "S3", "R1", "R2", "R3", "R4", "R5", "R6", "R7", "R8", "R9", "R10", "R11",
        "R15", "R16", "R17", "R18", "R19",
    ];
    for w in want {
        assert_eq!(
            counts.get(w),
            Some(&1),
            "rule {w} must be defined exactly once"
        );
    }
    assert_eq!(ids.len(), want.len(), "unexpected rule headings: {ids:?}");
}

#[test]
fn spec_reserves_effect_rules() {
    let text = spec_text();
    for r in ["R12", "R13", "R14"] {
        let hits: Vec<&str> = text.lines().filter(|l| l.contains(r)).collect();
        assert_eq!(
            hits.len(),
            1,
            "{r} must appear only in the reserving sentence, found {hits:?}"
        );
        assert!(
            hits[0].contains("reserved for the effects chapter"),
            "{r}: {}",
            hits[0]
        );
    }
}
