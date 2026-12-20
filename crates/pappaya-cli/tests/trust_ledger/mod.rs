use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::spec_part::{rendered, sections};

pub const OUTPUT: &str = "spec/known-holes.md";

const INTRO: &str = r#"# Known gaps and checks

This page is generated. Run `just known-holes` to update it. See [what to trust](trust-v0.md) before relying on a check.

## Readings the language rules exclude

Each row gives a rule and an example that exercises it. Other mistakes can still mislead a reader.

| What could mislead you | What the language does | Check |
|---|---|---|
| A pattern quietly reuses a constant as a new name | E4.3 refuses the binding with G0006. | [Pattern and constant](english-conformance/e4-bound-name-as-a-constant.expect) |
| Code looks like a comment | S1 and E1 have no comment syntax. | [Strict comment](../conformance/s1-lexical/comment-line.expect) and [English commentary](english-conformance/e1-commentary-refused.expect) |
| A name contains a lookalike letter from a different alphabet | S1 restricts strict identifiers to ASCII. | [Non-ASCII name](../conformance/s1-lexical/non-ascii-name.expect) |
| A macro or an overloaded operator gives a familiar expression a new meaning | S2 provides neither facility. | [Attempts to declare both](../crates/pappaya-cli/tests/trust.rs) |
| A local hides a parameter | R11 refuses the second binding with E0113. | [Reused parameter](../conformance/r11-top-level/local-reuses-parameter.expect) |
| The explanation uses different arithmetic | E7 maps the English operators to the strict expression itself. | [Order of operations](english-conformance/e7-times-first.expect) |
| An explanation silently changes the strict program | Under E13.2, `explain` checks the English it generates for strict code before printing it. It can refuse. | [Read-back and operator limits](../crates/pappaya-cli/tests/english.rs) |
| A sentence has two readings | E11.3 refuses an ambiguous reading with G0002. | [Two groupings](english-conformance/e11-two-readings-listed.expect) |

## What the evidence supports

| Claim or question | Evidence and limit |
|---|---|
| Are the specified cases checked? | [Core conformance](../conformance/README.md) and [English cases](english-conformance/inventory.md) compare runs with recorded expectations. They cover examples. |
| Do the two execution paths agree? | [Native comparisons](../crates/pappaya-cli/tests/native.rs) exercise the interpreter and binaries on selected inputs. They share the reader and checker. |
| How long are the explanations? | [The word test](../crates/pappaya-english/tests/sayback_words.rs) enforces 25 words per sentence in the stated corpus. A user program can have longer sentences. |
| Can every accepted program be called memory-safe? | Pending. [Runtime assumptions](../crates/pappaya-rt/src/README.md) and the conformance runs leave unchecked code and host behavior. |
| Can a program use only permissions in a manifest? | Pending. This requires an authority test that attempts an undeclared action and observes its refusal before any effect. No such guarantee applies today. |

## Reported gaps

A dash in the user column means we have no recorded user report. It does not mean nobody encountered the problem. A closed entry keeps its regression case.

| ID | Kind | What happened | Found by | State | User report | Case |
|---|---|---|---|---|---|---|
| E13-257 | misleading say-back | A strict sum with 257 additions could produce English the reader refused. Now `explain` exits 3 without printing a program. | Project boundary test | closed | — | [Operator boundary](../crates/pappaya-cli/tests/english.rs) |

## Open gaps

A specification row describes the intended behavior. A test of the table checks that description. The listed behavior is still missing in the stated mode. Diagnostic gaps come from the [current diagnostic contract](diagnostics-v1.md#what-this-is).

| ID | Kind | Case | Found by | State | User report | Check |
|---|---|---|---|---|---|---|
"#;

pub fn section_id(heading: &str) -> String {
    heading.to_lowercase().replace(' ', "-")
}

fn diagnostics(source: &str) -> Vec<String> {
    let shown = rendered(source);
    let today = shown
        .paragraphs
        .iter()
        .find(|line| line.starts_with("Today."))
        .expect("missing diagnostic status");
    let mut output = Vec::new();
    if today.contains("a probe of the toolchain that fails is written at stage `build`") {
        output.push("| D1-probe | not yet enforced | A failed toolchain probe reports the build stage | Diagnostic specification | open | — | [Probe result](../crates/pappaya-cli/tests/diagnostics_json.rs) |".to_owned());
    }
    if today.contains("Not yet enforced: a native binary reads `PAPPAYA_DIAGNOSTICS`") {
        output.push("| D1-native | not yet enforced | A native binary ignores `PAPPAYA_DIAGNOSTICS` | Diagnostic specification | open | — | [Native switch](../crates/pappaya-cli/tests/diagnostic_format.rs) |".to_owned());
    }
    output
}

fn row_id(name: &str, case: &str) -> String {
    format!("{}-{case}", name.trim_end_matches(".md"))
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase()
}

pub fn gaps(name: &str, source: &str) -> Vec<String> {
    let mut output = if name == "diagnostics-v1.md" {
        diagnostics(source)
    } else {
        Vec::new()
    };
    let mut ids = BTreeSet::new();
    let parts = sections(source);
    let start = source.len() - parts.iter().map(|(_, part)| part.len()).sum::<usize>();
    let lead = (String::new(), &source[..start]);
    for (heading, section) in std::iter::once(lead).chain(parts) {
        let location = if heading.is_empty() {
            String::new()
        } else {
            format!("#{}", section_id(&heading))
        };
        let test = match heading.as_str() {
            "Editions" => "[Edition policy](../crates/pappaya-cli/tests/edition_policy.rs)",
            "Upgrades" => "[Upgrade rule](../crates/pappaya-cli/tests/upgrade_rule.rs)",
            "Limits" => "[Limit table](../crates/pappaya-cli/tests/limits_table.rs)",
            _ => "No dedicated case",
        };
        for table in rendered(section).tables {
            let Some((columns, rows)) = table.split_first() else {
                continue;
            };
            let today = columns.iter().position(|s| s == "Today");
            let mode = columns.iter().position(|s| s == "Modes");
            let mut subject = "";
            for row in rows {
                if !row[0].is_empty() {
                    subject = &row[0];
                }
                let Some(status) = today
                    .and_then(|i| row.get(i))
                    .filter(|s| s.starts_with("not yet enforced"))
                else {
                    continue;
                };
                assert!(!subject.is_empty(), "missing subject in {name}: {row:?}");
                let case = match mode {
                    Some(i) => format!("{subject} ({})", row[i]),
                    None => subject.to_owned(),
                };
                let id = row_id(name, &case);
                assert!(ids.insert(id.clone()), "duplicate gap {id}");
                let work = status.strip_prefix("not yet enforced: ").unwrap_or(status);
                output.push(format!(
                    "| {id} | not yet enforced | {} · {} | [{name}]({name}{location}) | open | — | {test} |",
                    case.replace('|', "\\|"),
                    work.replace('|', "\\|")
                ));
            }
        }
    }
    output
}

pub fn ledger(root: &Path) -> String {
    let mut chapters: Vec<_> = fs::read_dir(root.join("spec"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "md"))
        .filter(|p| {
            !matches!(
                p.file_name().unwrap().to_str().unwrap(),
                "README.md" | "trust-v0.md" | "known-holes.md"
            )
        })
        .collect();
    chapters.sort();
    let mut content = INTRO.to_owned();
    for path in chapters {
        let name = path.file_name().unwrap().to_str().unwrap();
        let text =
            fs::read_to_string(&path).unwrap_or_else(|err| panic!("cannot read {name}: {err}"));
        for line in gaps(name, &text) {
            content.push_str(&line);
            content.push('\n');
        }
    }
    content
}
