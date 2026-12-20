mod command;
mod root;
pub mod spec_part;
mod trust_ledger;

use std::fs;
use std::path::Path;

use pulldown_cmark::{Event, Options, Parser, Tag};
use root::repo_root;
use spec_part::{read, rendered, rows, sections};
use trust_ledger::{OUTPUT, gaps, ledger, section_id};

const PARTS: &[&str] = &["Part", "What a fault could do", "What checks it today"];

#[test]
fn the_known_holes_are_current() {
    let expected = ledger(&repo_root());
    let actual = fs::read_to_string(repo_root().join(OUTPUT)).unwrap_or_default();
    assert_eq!(actual, expected, "run just known-holes");
}

#[test]
fn the_limits_keep_the_mode_and_the_subject_of_a_continuation_row() {
    let text = "## Limits\n\n| Limit | Boundary | Outcome | Modes | Today |
|---|---|---|---|---|
| Buffer size | 8 | stop | run | enforced |
| | 9 | stop | native | not yet enforced: buffer limits |
| | 9 | stop | budgeted | not yet enforced: buffer limits |
";
    let rows = gaps("core.md", text);
    assert_eq!(rows.len(), 2);
    assert!(rows[0].contains("Buffer size") && rows[0].contains("native"));
    assert!(rows[1].contains("Buffer size") && rows[1].contains("budgeted"));
    assert!(rows[0].contains("buffer limits"));
    let fixed = text.replace("not yet enforced: buffer limits", "enforced");
    assert!(gaps("core.md", &fixed).is_empty());
}

#[test]
fn adding_a_new_table_entry_makes_the_previous_list_stale() {
    let old = "## Future\n\n| Topic | Policy | Today |\n|---|---|---|\n| Existing | B | not yet enforced: first policy |\n";
    let added = format!("{old}| Added | A | not yet enforced: second policy |\n");
    let fresh = gaps("future.md", &added);
    assert_ne!(fresh, gaps("future.md", old));
    assert_eq!(fresh.len(), 2);
    assert!(fresh[1].contains("Added"));
    let example = format!("```text\n{added}```\n");
    assert!(gaps("future.md", &example).is_empty());
}

#[test]
fn every_trusted_part_names_a_file_and_its_evidence_exists() {
    let trust = read("spec/trust-v0.md");
    let table = rendered(&trust);
    let parts = rows(&table, PARTS).unwrap();
    let names: Vec<_> = parts
        .iter()
        .map(|row| row[0].split(',').next().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "English reader and mapping",
            "Say-back",
            "Checker",
            "Interpreter",
            "Lowering to Rust",
            "Runtime unsafe sites",
            "Pinned Rust compiler (rustc) and LLVM",
            "System linker",
            "Rust standard library and system C library",
            "Runtime cache",
        ]
    );
    assert!(parts.iter().all(|row| row.iter().all(|s| !s.is_empty())));
    let root = repo_root();
    assert_eq!(missing(&root, &trust), Vec::<String>::new());
    assert_eq!(missing(&root, &read(OUTPUT)), Vec::<String>::new());
}

#[test]
fn a_missing_source_or_evidence_file_is_reported() {
    let text = "| Part | What a fault could do | What checks it today |\n|---|---|---|
| Part, `crates/absent.rs` | Fail | [Test](missing.rs) |";
    assert_eq!(
        missing(&repo_root(), text),
        ["crates/absent.rs", "missing.rs"]
    );
}

#[test]
fn a_trust_row_without_a_source_is_incomplete() {
    let text = "| Part | What a fault could do | What checks it today |\n|---|---|---|
| Reader | Fail | Check |";
    assert_eq!(missing(&repo_root(), text), ["no file for Reader"]);
}

fn missing(root: &Path, text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if let Some(parts) = rows(&rendered(text), PARTS) {
        for part in parts {
            let files: Vec<_> = part[0].split('`').skip(1).step_by(2).collect();
            if files.is_empty() {
                problems.push(format!("no file for {}", part[0]));
            }
            for file in files {
                if !root.join(file).is_file() {
                    problems.push(file.to_owned());
                }
            }
        }
    }
    for event in Parser::new_ext(text, Options::ENABLE_TABLES) {
        if let Event::Start(Tag::Link { dest_url, .. }) = event {
            let (file, fragment) = dest_url.split_once('#').unwrap_or((&dest_url, ""));
            if file.is_empty() || file.contains("://") {
                continue;
            }
            let target = root.join("spec").join(file);
            if !target.is_file() {
                problems.push(file.to_owned());
            } else if !fragment.is_empty() {
                let content = fs::read_to_string(target).unwrap();
                if !sections(&content)
                    .iter()
                    .any(|(h, _)| section_id(h) == fragment)
                {
                    problems.push(dest_url.to_string());
                }
            }
        }
    }
    problems
}

#[test]
fn an_upgrade_and_an_edition_link_to_their_own_sections() {
    let text = "## Editions\n\n| Topic | Policy | Today |\n|---|---|---|\n| First | A | not yet enforced: first policy |\n\n## Upgrades\n\n| Topic | Policy | Today |\n|---|---|---|\n| Second | B | not yet enforced: second policy |\n";
    let found = gaps("editions-v0.md", text);
    assert_eq!(found.len(), 2);
    assert!(found[0].contains("editions-v0.md#editions"));
    assert!(found[1].contains("editions-v0.md#upgrades"));
}

#[test]
fn the_grammar_has_no_macro_or_operator_declaration() {
    for declaration in [
        "macro times(x: Int) -> Int { return x; }",
        "function +(x: Int, y: Int) -> Int { return x; }",
    ] {
        let source = format!("{declaration}\nfunction main() {{}}");
        assert!(pappaya_syntax::parse(&source).is_err(), "{source}");
    }
    let plain = "function plus(x: Int, y: Int) -> Int { return x + y; }\nfunction main() {}";
    pappaya_syntax::parse(plain).unwrap();
}

#[test]
fn the_three_entry_points_link_both_pages() {
    for (file, prefix) in [
        ("README.md", "/spec/"),
        ("SECURITY.md", "spec/"),
        ("spec/README.md", ""),
    ] {
        let text = read(file);
        let links: Vec<_> = Parser::new_ext(&text, Options::ENABLE_TABLES)
            .filter_map(|event| match event {
                Event::Start(Tag::Link { dest_url, .. }) => Some(dest_url.to_string()),
                _ => None,
            })
            .collect();
        for name in ["trust-v0.md", "known-holes.md"] {
            assert!(
                links.contains(&format!("{prefix}{name}")),
                "missing {name} in {file}"
            );
        }
    }
}

#[test]
fn a_missing_section_is_not_a_working_link() {
    let source = "[Good](pappaya-v0.md#limits) and [Bad](editions-v0.md#gone)";
    assert_eq!(missing(&repo_root(), source), ["editions-v0.md#gone"]);
}

#[test]
fn the_inventory_accounts_for_diagnostic_repairs_and_all_pending_table_rows() {
    let text = read(OUTPUT);
    let page = rendered(&text);
    let entries = rows(
        &page,
        &[
            "ID",
            "Kind",
            "Case",
            "Found by",
            "State",
            "User report",
            "Check",
        ],
    )
    .unwrap();
    for entry in entries {
        assert_eq!(entry[1], "not yet enforced");
        assert_eq!(entry[4], "open");
        assert!(
            entry.iter().all(|cell| !cell.is_empty()),
            "incomplete entry {entry:?}"
        );
    }
    let reported = rows(
        &page,
        &[
            "ID",
            "Kind",
            "What happened",
            "Found by",
            "State",
            "User report",
            "Case",
        ],
    )
    .unwrap();
    for id in ["D1-probe", "D1-native"] {
        assert_eq!(
            reported
                .iter()
                .filter(|row| row[0] == id && row[4] == "closed")
                .count(),
            1,
            "{id}"
        );
        assert!(!entries.iter().any(|row| row[0] == id), "{id}");
    }
    let diagnostics = read("spec/diagnostics-v1.md");
    let document = rendered(&diagnostics);
    let today = document
        .paragraphs
        .iter()
        .find(|line| line.starts_with("Today."))
        .expect("diagnostic status");
    assert!(
        !today.to_lowercase().contains("not yet enforced"),
        "record new diagnostic exceptions in the ledger"
    );
    for item in fs::read_dir(repo_root().join("spec")).unwrap() {
        let file = item.unwrap().path();
        if file.extension().is_none_or(|ext| ext != "md") || file.ends_with("known-holes.md") {
            continue;
        }
        let name = file.file_name().unwrap().to_str().unwrap();
        let spec = rendered(&fs::read_to_string(&file).unwrap());
        let pending = spec
            .tables
            .iter()
            .flatten()
            .filter(|row| {
                row.iter()
                    .any(|cell| cell.to_ascii_lowercase().starts_with("not yet enforced:"))
            })
            .count();
        let listed = entries.iter().filter(|entry| entry[3] == name).count();
        assert_eq!(pending, listed, "gap count for {name}");
    }
}
