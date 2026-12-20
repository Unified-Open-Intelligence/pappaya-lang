use std::fs;

use pappaya_cases::case::cases_in;
use pappaya_cases::inventory::{INVENTORY_FILE, changed_tallies, inventory};
use pappaya_cases::spec_cases_folder;
use pappaya_cases::table::case_table;

const COMMAND: &str = "just english-cases";

fn lines<T: ToString>(items: &[T]) -> String {
    items
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_inventory_holds_the_count_of_every_class() {
    let folder = spec_cases_folder();
    let cases = cases_in(&folder).expect("the cases");
    let held = fs::read_to_string(folder.join(INVENTORY_FILE)).unwrap_or_default();
    let changes = changed_tallies(&held, &cases);
    assert!(changes.is_empty(), "{}\nrun `{COMMAND}`", lines(&changes));
    assert_eq!(held, inventory(&cases), "run `{COMMAND}`");
}

#[test]
fn every_row_of_the_case_table_has_the_cells_its_case_makes() {
    let folder = spec_cases_folder();
    let cases = cases_in(&folder).expect("the cases");
    let readme = fs::read_to_string(folder.join("README.md")).expect("the cases README");
    let table = case_table(&readme, &cases).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        table.problems.is_empty(),
        "{}\nrun `{COMMAND}`",
        lines(&table.problems)
    );
    assert!(table.text == readme, "run `{COMMAND}`");
}
