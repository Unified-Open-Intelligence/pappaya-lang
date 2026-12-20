use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const REQUIRED: &str = "run_aborts_when_standard_output_is_gone";
const DIFFERENTIAL: &str = "every_program_behaves_the_same_interpreted_and_built";
const LIST_READ: &str = "eval::tests::summing_a_list_by_index_copies_no_list_items_at_any_size";
const LOOKUP: &str =
    "env::tests::each_lookup_compares_at_most_two_names_at_100_000_and_200_000_locals";
const OTHER: &str = "the_sum_is_printed";

static NEXT_FOLDER: AtomicUsize = AtomicUsize::new(0);

struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        let folder = std::env::temp_dir().join(format!(
            "pappaya-required-tests-{}-{}",
            std::process::id(),
            NEXT_FOLDER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&folder).expect("a fresh folder");
        Folder(folder)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let file = self.0.join(name);
        fs::write(&file, text).expect("a written file");
        file
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn steps_script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ci/steps.sh")
}

fn step_five(folder: &Folder, required: &Path) -> Output {
    Command::new("bash")
        .arg(steps_script())
        .env("PAPPAYA_ONLY_STEPS", "5")
        .env("PAPPAYA_STEP_OUTPUT", &folder.0)
        .env("PAPPAYA_REQUIRED_TESTS", required)
        .output()
        .expect("bash starts")
}

fn run_with(results: &str, required: &str) -> Output {
    let folder = Folder::new();
    folder.write("tests.txt", results);
    let list = folder.write("required.txt", required);
    step_five(&folder, &list)
}

fn report(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn passes(output: &Output) {
    assert!(
        output.status.success(),
        "step 5 failed:\n{}",
        report(output)
    );
    assert!(report(output).contains("step 5 required-tests: exit 0"));
}

fn fails(output: &Output, why: &str) {
    assert!(
        !output.status.success(),
        "step 5 passed when {why}:\n{}",
        report(output)
    );
    assert!(report(output).contains("step 5 required-tests: exit 1"));
}

fn ok(name: &str) -> String {
    format!("test {name} ... ok\n")
}

#[test]
fn a_required_test_that_passed_once_passes_the_step() {
    passes(&run_with(
        &format!("{}{}", ok(REQUIRED), ok(OTHER)),
        &format!("{REQUIRED}\n"),
    ));
}

#[test]
fn a_required_test_with_no_result_fails_the_step() {
    fails(
        &run_with(&ok(OTHER), &format!("{REQUIRED}\n")),
        "the test never ran",
    );
}

#[test]
fn a_required_test_that_passed_twice_fails_the_step() {
    fails(
        &run_with(
            &format!("{}{}", ok(REQUIRED), ok(REQUIRED)),
            &format!("{REQUIRED}\n"),
        ),
        "the test has two results",
    );
}

#[test]
fn a_pass_beside_an_ignored_result_fails_the_step() {
    fails(
        &run_with(
            &format!("{}test {REQUIRED} ... ignored\n", ok(REQUIRED)),
            &format!("{REQUIRED}\n"),
        ),
        "the test was also ignored",
    );
}

#[test]
fn a_failed_required_test_fails_the_step() {
    fails(
        &run_with(
            &format!("test {REQUIRED} ... FAILED\n"),
            &format!("{REQUIRED}\n"),
        ),
        "the test failed",
    );
}

#[test]
fn a_last_name_without_a_newline_is_still_required() {
    let output = run_with(&ok(REQUIRED), &format!("{REQUIRED}\n{OTHER}"));
    fails(&output, "the last name has no newline");
    assert!(report(&output).contains(&format!(
        "required test {OTHER}: passed 0 time(s), 0 result(s)"
    )));
}

#[test]
fn an_empty_list_fails_the_step() {
    fails(&run_with(&ok(REQUIRED), ""), "the list is empty");
}

#[test]
fn a_list_of_blank_lines_fails_the_step() {
    fails(&run_with(&ok(REQUIRED), "\n\n"), "the list names no test");
}

#[test]
fn a_missing_list_fails_the_step() {
    let folder = Folder::new();
    folder.write("tests.txt", &ok(REQUIRED));
    let output = step_five(&folder, &folder.0.join("no-such-list.txt"));
    fails(&output, "the list is missing");
    assert!(report(&output).contains("is missing, unreadable or empty"));
}

fn checked_in_list() -> Vec<String> {
    fs::read_to_string(steps_script().with_file_name("required-tests.txt"))
        .expect("ci/required-tests.txt is readable")
        .lines()
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

#[test]
fn the_checked_in_list_names_the_closed_standard_output_test() {
    assert!(checked_in_list().iter().any(|name| name == REQUIRED));
}

#[test]
fn the_checked_in_list_names_the_differential_test() {
    assert!(checked_in_list().iter().any(|name| name == DIFFERENTIAL));
}

#[test]
fn the_checked_in_list_names_the_list_read_test() {
    assert!(checked_in_list().iter().any(|name| name == LIST_READ));
}

#[test]
fn the_checked_in_list_names_the_lookup_test() {
    assert!(checked_in_list().iter().any(|name| name == LOOKUP));
}

fn merge_rule() -> String {
    let contributing =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../CONTRIBUTING.md"))
            .expect("CONTRIBUTING.md is readable");
    let (_, after) = contributing
        .split_once("\n## Review and merging\n")
        .expect("CONTRIBUTING.md has the merge rule's section");
    after
        .split_once("\n## ")
        .map_or(after, |(section, _)| section)
        .to_string()
}

#[test]
fn the_merge_rule_names_every_required_test() {
    let rule = merge_rule();
    for name in checked_in_list() {
        assert!(
            rule.contains(&format!("`{name}`")),
            "the merge rule in CONTRIBUTING.md does not name the required test {name}"
        );
    }
}
