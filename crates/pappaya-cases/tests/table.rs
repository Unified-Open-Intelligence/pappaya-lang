use pappaya_cases::case::{Case, Form};
use pappaya_cases::table::{Cell, HEADER, RowProblem, Table, TableError, case_table};

fn case(name: &str, rule: &str, form: Form, refusal: Option<&str>) -> Case {
    Case {
        name: name.to_string(),
        rule: rule.to_string(),
        form,
        refusal: refusal.map(str::to_string),
        has_control: false,
        strict_lines: refusal.is_none(),
    }
}

fn cases() -> Vec<Case> {
    vec![
        case("a-file", "E1", Form::File, None),
        case("a-folder", "E2", Form::Folder, Some("G0007")),
        case("a-strict-case", "E3", Form::Strict, None),
    ]
}

const FILE_ROW: &str =
    "| `a-file` | E1 | `a-file.pap`, `a-file.expect` | `accept` + strict | A file. |";
const FOLDER_ROW: &str =
    "| `a-folder` | E2 | `a-folder` (folder), `a-folder.expect` | `refuse G0007` | A folder. |";
const STRICT_ROW: &str = "| `a-strict-case` | E3 | `a-strict-case.papx`, `a-strict-case.expect` | `accept` from strict | Strict. |";

fn readme_with(rows: &[&str]) -> String {
    format!(
        "# cases\n\nText before.\n\n{HEADER}\n|---|---|---|---|---|\n{}\n\nText after.\n",
        rows.join("\n")
    )
}

fn table(readme: &str) -> Table {
    case_table(readme, &cases()).expect("a case table")
}

fn cell(case: &str, cell: Cell, held: &str, made: &str) -> RowProblem {
    RowProblem::Cell {
        case: case.to_string(),
        cell,
        held: held.to_string(),
        made: made.to_string(),
    }
}

#[test]
fn a_table_as_its_cases_make_it_has_no_problem_and_is_written_as_it_is() {
    let readme = readme_with(&[FILE_ROW, FOLDER_ROW, STRICT_ROW]);
    assert_eq!(
        table(&readme),
        Table {
            text: readme.clone(),
            problems: vec![]
        }
    );
}

#[test]
fn a_hand_edited_generated_cell_is_named_and_only_its_span_is_written_again() {
    let readme = readme_with(&[FILE_ROW, FOLDER_ROW, STRICT_ROW]);
    for (edited, problem) in [
        (
            "| `a-file` | E9 | `a-file.pap`, `a-file.expect` | `accept` + strict | A file. |",
            cell("a-file", Cell::Rule, "E9", "E1"),
        ),
        (
            "| `a-file` | E1 | `a-file.expect` | `accept` + strict | A file. |",
            cell(
                "a-file",
                Cell::Files,
                "`a-file.expect`",
                "`a-file.pap`, `a-file.expect`",
            ),
        ),
        (
            "| `a-file` | E1 | `a-file.pap`, `a-file.expect` | `accept` | A file. |",
            cell("a-file", Cell::Expect, "`accept`", "`accept` + strict"),
        ),
    ] {
        assert_eq!(
            table(&readme_with(&[edited, FOLDER_ROW, STRICT_ROW])),
            Table {
                text: readme.clone(),
                problems: vec![problem]
            }
        );
    }
}

#[test]
fn swapping_the_files_cells_of_two_rows_names_both_and_keeps_each_description_beside_its_case() {
    let swapped = readme_with(&[
        "| `a-file` | E1 | `a-folder` (folder), `a-folder.expect` | `accept` + strict | A file. |",
        "| `a-folder` | E2 | `a-file.pap`, `a-file.expect` | `refuse G0007` | A folder. |",
        STRICT_ROW,
    ]);
    assert_eq!(
        table(&swapped),
        Table {
            text: readme_with(&[FILE_ROW, FOLDER_ROW, STRICT_ROW]),
            problems: vec![
                cell(
                    "a-file",
                    Cell::Files,
                    "`a-folder` (folder), `a-folder.expect`",
                    "`a-file.pap`, `a-file.expect`"
                ),
                cell(
                    "a-folder",
                    Cell::Files,
                    "`a-file.pap`, `a-file.expect`",
                    "`a-folder` (folder), `a-folder.expect`"
                ),
            ]
        }
    );
}

#[test]
fn a_new_row_with_only_its_case_and_description_gets_its_three_cells() {
    let readme = readme_with(&["| `a-file` |  |  |  | A file. |", FOLDER_ROW, STRICT_ROW]);
    assert_eq!(
        table(&readme),
        Table {
            text: readme_with(&[FILE_ROW, FOLDER_ROW, STRICT_ROW]),
            problems: vec![
                cell("a-file", Cell::Rule, "", "E1"),
                cell("a-file", Cell::Files, "", "`a-file.pap`, `a-file.expect`"),
                cell("a-file", Cell::Expect, "", "`accept` + strict"),
            ]
        }
    );
}

#[test]
fn padding_escaped_pipes_and_crlf_line_ends_are_kept_byte_for_byte() {
    let padded = "|  `a-file`   |   E1  | `a-file.pap`, `a-file.expect` |  `accept` + strict |   A file \\| with a pipe.   |";
    let readme = readme_with(&[padded, FOLDER_ROW, STRICT_ROW]).replace('\n', "\r\n");
    assert_eq!(
        table(&readme),
        Table {
            text: readme.clone(),
            problems: vec![]
        }
    );
    let edited = readme.replacen("   E1  ", "   E7  ", 1);
    assert_eq!(
        table(&edited),
        Table {
            text: readme,
            problems: vec![cell("a-file", Cell::Rule, "E7", "E1")]
        }
    );
}

#[test]
fn a_separator_that_does_not_match_the_header_is_refused() {
    for separator in [
        "|---|---|---|---|",
        "|---|---|---|---|---|---|",
        "|---|---|x|---|---|",
        "",
    ] {
        let readme = readme_with(&[FILE_ROW, FOLDER_ROW, STRICT_ROW])
            .replace("|---|---|---|---|---|", separator);
        assert_eq!(
            case_table(&readme, &cases()),
            Err(TableError::Separator { line: 6 }),
            "{separator}"
        );
    }
    let aligned = readme_with(&[FILE_ROW, FOLDER_ROW, STRICT_ROW])
        .replace("|---|---|---|---|---|", "| :--- | :---: | ---: | - | --- |");
    assert_eq!(
        table(&aligned),
        Table {
            text: aligned.clone(),
            problems: vec![]
        }
    );
}

#[test]
fn a_readme_without_the_header_is_refused() {
    let readme =
        readme_with(&[FILE_ROW]).replace(HEADER, "| Rule | Files | Expect | What it checks |");
    assert_eq!(case_table(&readme, &cases()), Err(TableError::NoHeader));
}

#[test]
fn a_row_with_no_case_a_case_with_no_row_a_second_row_a_short_row_and_a_bad_key_are_named() {
    for (rows, problems) in [
        (
            vec![
                "| `gone` | E1 | `gone.pap`, `gone.expect` | `accept` + strict | Gone. |",
                FOLDER_ROW,
                STRICT_ROW,
            ],
            vec![
                RowProblem::NoCase {
                    key: "gone".to_string(),
                },
                RowProblem::NoRow {
                    case: "a-file".to_string(),
                },
            ],
        ),
        (
            vec![FILE_ROW, FOLDER_ROW, FILE_ROW, STRICT_ROW],
            vec![RowProblem::SecondRow {
                key: "a-file".to_string(),
            }],
        ),
        (
            vec![
                "| `a-file` | E1 | `a-file.expect` |",
                FOLDER_ROW,
                STRICT_ROW,
            ],
            vec![
                RowProblem::Shape { line: 7, cells: 3 },
                RowProblem::NoRow {
                    case: "a-file".to_string(),
                },
            ],
        ),
        (
            vec![
                "| a-file | E1 | `a-file.pap`, `a-file.expect` | `accept` + strict | A file. |",
                FOLDER_ROW,
                STRICT_ROW,
            ],
            vec![
                RowProblem::Key {
                    line: 7,
                    held: "a-file".to_string(),
                },
                RowProblem::NoRow {
                    case: "a-file".to_string(),
                },
            ],
        ),
    ] {
        let readme = readme_with(&rows);
        assert_eq!(
            table(&readme),
            Table {
                text: readme.clone(),
                problems
            }
        );
    }
}
