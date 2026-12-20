use pappaya_cases::case::{Case, Class, Form};
use pappaya_cases::inventory::{Change, Tally, changed_tallies, inventory};

fn case(name: &str, form: Form, refusal: Option<&str>) -> Case {
    Case {
        name: name.to_string(),
        rule: "E1".to_string(),
        form,
        refusal: refusal.map(str::to_string),
        has_control: false,
        strict_lines: refusal.is_none(),
    }
}

fn cases() -> Vec<Case> {
    vec![
        case("a-file", Form::File, None),
        case("another-file", Form::File, None),
        case("a-strict-case", Form::Strict, None),
        case("a-refusal", Form::File, Some("G0006")),
        case("a-folder-refusal", Form::Folder, Some("E0100")),
    ]
}

fn change(tally: Tally, held: usize, made: usize) -> Change {
    Change { tally, held, made }
}

#[test]
fn the_inventory_lists_every_class_then_every_refusal_and_every_case() {
    assert_eq!(
        inventory(&cases()),
        "# The English cases, counted by class\n\n\
         How many cases `spec/english-conformance/` holds in each class, read from their `.expect` files. \
         `just english-cases` writes this file; the tests of `crates/pappaya-cases` fail, naming the class, \
         when a case is added or removed and the file is not written again.\n\n\
         | Class | Cases |\n|---|---|\n\
         | accepted, one `.pap` file | 2 |\n\
         | accepted, a folder of `.pap` files | 0 |\n\
         | accepted, strict code first (`.papx`) | 1 |\n\
         | refused, `E0100` | 1 |\n\
         | refused, `G0006` | 1 |\n\
         | refused, every code | 2 |\n\
         | refused, with a control | 0 |\n\
         | every case | 5 |\n"
    );
}

#[test]
fn an_inventory_as_its_cases_make_it_has_no_change() {
    assert_eq!(changed_tallies(&inventory(&cases()), &cases()), vec![]);
}

#[test]
fn removing_a_case_names_its_class_and_the_totals() {
    let held = inventory(&cases());
    let mut fewer = cases();
    fewer.retain(|case| case.name != "a-refusal");
    assert_eq!(
        changed_tallies(&held, &fewer),
        vec![
            change(Tally::Class(Class::Refused("G0006".to_string())), 1, 0),
            change(Tally::EveryRefusal, 2, 1),
            change(Tally::EveryCase, 5, 4),
        ]
    );
}

#[test]
fn adding_cases_names_each_class_that_changed_a_new_code_included() {
    let held = inventory(&cases());
    let mut more = cases();
    more.push(case("a-folder", Form::Folder, None));
    more.push(case("a-new-refusal", Form::File, Some("G9999")));
    assert_eq!(
        changed_tallies(&held, &more),
        vec![
            change(Tally::Class(Class::AcceptedFolder), 0, 1),
            change(Tally::Class(Class::Refused("G9999".to_string())), 0, 1),
            change(Tally::EveryRefusal, 2, 3),
            change(Tally::EveryCase, 5, 7),
        ]
    );
}

#[test]
fn a_missing_inventory_names_every_class_the_cases_make() {
    assert_eq!(
        changed_tallies("", &cases()),
        vec![
            change(Tally::Class(Class::AcceptedFile), 0, 2),
            change(Tally::Class(Class::AcceptedStrict), 0, 1),
            change(Tally::Class(Class::Refused("E0100".to_string())), 0, 1),
            change(Tally::Class(Class::Refused("G0006".to_string())), 0, 1),
            change(Tally::EveryRefusal, 0, 2),
            change(Tally::EveryCase, 0, 5),
        ]
    );
}

#[test]
fn a_refusal_gaining_a_control_changes_only_the_control_tally() {
    let mut entries = cases();
    let held = inventory(&entries);
    let refused = entries
        .iter_mut()
        .find(|case| case.refusal.is_some())
        .unwrap();
    refused.has_control = true;
    assert_eq!(
        changed_tallies(&held, &entries),
        [change(Tally::WithControl, 0, 1)]
    );
    assert!(changed_tallies(&inventory(&entries), &entries).is_empty());
}
