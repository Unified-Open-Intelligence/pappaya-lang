use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use pappaya_cases::case::{Case, Class, Form, cases_in};
use pappaya_cases::inventory::{Change, INVENTORY_FILE, Tally, changed_tallies, inventory};
use pappaya_cases::table::{Cell, HEADER, RowProblem, case_table};

const OLD_FLAG: &str = "PAPPAYA_REGENERATE_CASES";
const STALE_TEST: &str =
    "verifying_a_stale_folder_names_each_change_and_leaves_every_byte_as_it_was";

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let scratch = env::temp_dir().join(format!("pappaya-cases-{}-{name}", std::process::id()));
        if scratch.exists() {
            fs::remove_dir_all(&scratch).expect("an old scratch folder is removed");
        }
        fs::create_dir_all(&scratch).expect("a scratch folder");
        Folder(scratch)
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).expect("a scratch file");
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).expect("a scratch file")
    }

    fn bytes(&self) -> BTreeMap<String, Vec<u8>> {
        fs::read_dir(&self.0)
            .expect("the scratch folder")
            .map(|entry| {
                let entry = entry.expect("an entry");
                (
                    entry.file_name().to_string_lossy().into_owned(),
                    fs::read(entry.path()).expect("a scratch file"),
                )
            })
            .collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if self.0.exists() {
            fs::remove_dir_all(&self.0).expect("the scratch folder is removed");
        }
    }
}

const FILE_ROW: &str =
    "| `a-file` | E1 | `a-file.pap`, `a-file.expect` | `accept` + strict | A file. |";
const REFUSAL_ROW: &str =
    "| `a-refusal` | E4 | `a-refusal.pap`, `a-refusal.expect` | `refuse G0005` | A refusal. |";

fn readme_with(rows: &[&str]) -> String {
    format!(
        "# cases\n\n{HEADER}\n|---|---|---|---|---|\n{}\n",
        rows.join("\n")
    )
}

fn stale_folder(name: &str) -> Folder {
    let folder = Folder::new(name);
    folder.write("a-file.pap", "Say 1.\n");
    folder.write(
        "a-file.expect",
        "rule: E1\nexpect: accept\nstrict: function main(out_0: Stdout) { print(out_0, \"1\"); }\noutput: 1\n",
    );
    folder.write("a-refusal.pap", "Say x.\n");
    folder.write(
        "a-refusal.expect",
        "rule: E4\nexpect: refuse\ndiagnostic: G0005 (E4) at sentence 1 (a-refusal.pap:1:1): Say x.\nmessage: x\n",
    );
    let only_the_file = [Case {
        name: "a-file".to_string(),
        rule: "E1".to_string(),
        form: Form::File,
        refusal: None,
        has_control: false,
        strict_lines: true,
    }];
    folder.write(INVENTORY_FILE, &inventory(&only_the_file));
    folder.write(
        "README.md",
        &readme_with(&[
            "| `a-file` | E9 | `a-file.pap`, `a-file.expect` | `accept` + strict | A file. |",
            "| `a-refusal` | E4 | `a-refusal.pap`, `a-refusal.expect` | `refuse G0001` | A refusal. |",
        ]),
    );
    folder
}

#[test]
fn verifying_a_stale_folder_names_each_change_and_leaves_every_byte_as_it_was() {
    let folder = stale_folder("verify");
    let before = folder.bytes();
    let cases = cases_in(&folder.0).expect("the scratch cases");
    assert_eq!(
        changed_tallies(&folder.read(INVENTORY_FILE), &cases),
        vec![
            Change {
                tally: Tally::Class(Class::Refused("G0005".to_string())),
                held: 0,
                made: 1
            },
            Change {
                tally: Tally::EveryRefusal,
                held: 0,
                made: 1
            },
            Change {
                tally: Tally::EveryCase,
                held: 1,
                made: 2
            },
        ]
    );
    let table = case_table(&folder.read("README.md"), &cases).expect("a case table");
    assert_eq!(
        table.problems,
        vec![
            RowProblem::Cell {
                case: "a-file".to_string(),
                cell: Cell::Rule,
                held: "E9".to_string(),
                made: "E1".to_string()
            },
            RowProblem::Cell {
                case: "a-refusal".to_string(),
                cell: Cell::Expect,
                held: "`refuse G0001`".to_string(),
                made: "`refuse G0005`".to_string()
            },
        ]
    );
    assert_eq!(folder.bytes(), before);
}

#[test]
fn verifying_a_stale_folder_with_the_old_flag_exported_still_fails_and_writes_nothing() {
    let child = Command::new(env::current_exe().expect("this test binary"))
        .args(["--exact", STALE_TEST, "--test-threads=1"])
        .env(OLD_FLAG, "1")
        .output()
        .expect("the stale-folder test runs again");
    let stdout = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success(), "{stdout}");
    assert!(stdout.contains("test result: ok. 1 passed"), "{stdout}");
}

fn generate(folder: &Folder) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_pappaya-cases"))
        .arg(&folder.0)
        .output()
        .expect("the generator runs")
}

#[test]
fn the_generator_writes_a_stale_folder_so_that_it_verifies() {
    let folder = stale_folder("generate");
    let output = generate(&folder);
    assert!(output.status.success(), "{output:?}");
    let cases = cases_in(&folder.0).expect("the scratch cases");
    assert_eq!(folder.read(INVENTORY_FILE), inventory(&cases));
    assert_eq!(
        folder.read("README.md"),
        readme_with(&[FILE_ROW, REFUSAL_ROW])
    );
    let again = folder.bytes();
    assert!(generate(&folder).status.success());
    assert_eq!(folder.bytes(), again);
}

#[test]
fn the_generator_writes_nothing_when_a_row_names_no_case() {
    let folder = stale_folder("refuse");
    folder.write(
        "README.md",
        &readme_with(&[
            FILE_ROW,
            REFUSAL_ROW,
            "| `gone` | E1 | `gone.pap`, `gone.expect` | `accept` | Gone. |",
        ]),
    );
    let before = folder.bytes();
    let output = generate(&folder);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(folder.bytes(), before);
}
