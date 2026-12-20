mod command;
mod common;
mod grammar_metrics;

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use common::{Scratch, text};

use grammar_metrics::*;

const CANCELLING_DISCRIMINANT_ROOTS: [f64; 2] = [-50_000_001.0, -50_000_000.0];
const IDENTICAL_SAMPLE: [f64; 3] = [99.9, 99.9, 99.9];
const LARGE_IDENTICAL_SAMPLE: [f64; 3] = [1e308, 1e308, 1e308];
const FAR_AND_NEAR: [f64; 3] = [1e200, 1e-200, power_of_two(-1074)];
const OVERFLOW_REFUSAL: &str = "the result does not fit in an Int";
const EVALUATIONS: [(&str, Option<i64>); 8] = [
    ("-9223372036854775808", Some(i64::MIN)),
    ("9223372036854775807 + 1", i64::MAX.checked_add(1)),
    ("-9223372036854775808 - 1", i64::MIN.checked_sub(1)),
    (
        "3037000500 * 3037000500",
        3_037_000_500_i64.checked_mul(3_037_000_500),
    ),
    ("-9223372036854775808 / -1", i64::MIN.checked_div(-1)),
    ("-(-9223372036854775808)", i64::MIN.checked_neg()),
    ("2 * (3 + 4) - 10 / 5", Some(2 * (3 + 4) - 10 / 5)),
    ("2 - 3 * -4", Some(2 - 3 * -4)),
];
const MIDPOINT_SAMPLE: [f64; 2] = [2.5, 3.5];
const TEXTBOOK_SAMPLE: [f64; 8] = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0];
const OVERDRAFTS_CENTS: [i128; 2] = [1000, 400];
const SMALL_TIES: [(i128, i128); 4] = [(5, 2), (-5, 2), (7, 2), (-7, 2)];
const SMALLEST_INT_DIVISION: (i128, i128) = (i64::MIN as i128, 120_000);
const NEGATIVE_DENOMINATOR_DIVISIONS: [(i128, i128); 4] = [(1, -3), (5, -2), (-5, -2), (4, -2)];
const LARGE_REMAINDER_DIVISION: (i128, i128) =
    (5_000_000_000_000_000_000, 6_000_000_000_000_000_000);
const BASIS_POINTS_IN_ONE: i128 = 10_000;
const MATRIX_REFUSALS: [&str; 4] = [
    "cannot multiply 2x2 by 3x1",
    "every row needs 2 numbers",
    "a matrix needs at least one row",
    "a matrix needs at least one column",
];
const STATISTICS_NONE_CASES: [&str; 3] = [
    "mean([])",
    "sample_deviation([])",
    "sample_deviation([5.0])",
];
const JSON_GOOD_FILE: &str = "orders.json";
const RAW_BYTES_FIXTURE: &str = "refused-carriage-return.json";
const JSON_OVERFLOW_FILES: [&str; 2] = ["overflow-total.json", "overflow-sum.json"];
const JSON_OVERFLOW_REASON: &str = "the total does not fit in an Int";
const ACCEPTED_IN_GOOD_FILE: [&str; 7] = ["\\\"", "\\\\", "\\/", "\\n", "\\t", "false", "null"];
const SHORT_LIMIT_MILLIS: u64 = 300;
type QuadraticCase = ((f64, f64, f64), &'static str, [f64; 2]);
const SWEEP_MANTISSAS: [f64; 4] = [1.0, 1.25, 1.5, 1.999_999_999_999_999_8];
const SWEEP_SPREADS: [i32; 4] = [1, 2, 10, 52];
const SWEEP_RANDOM_SAMPLES: usize = 400;
const SWEEP_ROOT_GAPS: [i32; 5] = [0, 1, 3, 30, 52];
const SWEEP_MINIMUM_CASES: usize = 300;
const SWEEP_MINIMUM_PER_KIND: usize = 20;
const B_DOMINANCE: i32 = 120;
const DISTANCE_WITNESSES: [[f64; 3]; 6] = [
    [4.1, 6.4, 0.7],
    [0.007, 0.0, 0.0],
    [
        -2.408_176_501_834_510_2e56,
        5.482_104_327_677_289e56,
        -1.797_176_462_514_700_3e56,
    ],
    [
        1.030_977_544_493_828_4e50,
        1.030_977_544_493_828_4e50,
        1.030_977_544_493_828_4e50,
    ],
    [
        -1.531_441_201_411_287_7,
        0.165_554_817_853_726_17,
        -0.221_760_126_728_943_85,
    ],
    [9_007_199_254_740_992.0, 134_217_728.0, 1.0],
];
const ROUNDED_WITNESS: [f64; 3] = DISTANCE_WITNESSES[4];
const EXACT_TIE_WITNESS: [f64; 3] = DISTANCE_WITNESSES[5];
const CORNER_POINTS: usize = 3;
const ROUNDED_WITNESS_DISTANCE: f64 = 1.556_244_873_052_266_9;
const NEAR_TIE_WITNESS: [f64; 3] = [9_007_199_254_740_994.0, 134_217_728.0, 2.0];
const NEAR_TIE_LEG: u64 = 1 << 27;
const NEAR_TIE_OFFSETS: i64 = 2;
const NEAR_TIE_TOP_EXPONENT: i32 = 54;
const SMALL_WHOLE_SIDE: usize = 1 << 20;
const ZERO_CONSTANT_QUADRATIC: (f64, f64, f64) = (1.0, power_of_two(-600), 0.0);
const ADJACENT_SAMPLE: [f64; 2] = [4_503_599_627_370_496.0, 4_503_599_627_370_497.0];
const POSITIVE_MEAN_WITNESS: [f64; 3] = [3.0, 7.0, 36_028_797_018_963_968.0];
const LINE_END_DECLARATIONS: [&str; 2] =
    ["* text eol=lf", "refused-carriage-return.json -text -eol"];
fn programs_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/grammar-gap-programs")
}

fn names_with(suffix: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(programs_dir())
        .expect("the programs folder")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(suffix))
        .collect();
    names.sort();
    names
}

fn recorded(program: &str) -> String {
    fs::read_to_string(programs_dir().join(format!("{program}.out")))
        .unwrap_or_else(|e| panic!("{program} has no recorded output: {e}"))
}

fn pappaya(args: &[&str], dir: &Path) -> Outcome {
    let mut command = command::pappaya();
    command.current_dir(dir).args(args);
    run_limited(command, LIMIT)
        .1
        .unwrap_or_else(|why| panic!("pappaya {args:?} {why}"))
}

fn copy_programs_into(scratch: &Scratch) {
    for entry in fs::read_dir(programs_dir()).expect("the programs folder") {
        let entry = entry.expect("entry");
        fs::copy(entry.path(), scratch.dir().join(entry.file_name())).expect("a copy");
    }
}

fn variants_in(text: &str, choice: &str) -> Vec<String> {
    let marker = format!("{choice}.");
    text.match_indices(&marker)
        .map(|(at, _)| {
            text[at + marker.len()..]
                .chars()
                .take_while(char::is_ascii_alphabetic)
                .collect()
        })
        .collect()
}

fn month_interest(balance_cents: i128) -> i128 {
    half_even(
        balance_cents * BASIS_POINTS_PER_YEAR,
        BASIS_POINTS_IN_ONE * MONTHS_PER_YEAR,
    )
}

fn half_even(numerator: i128, denominator: i128) -> i128 {
    let (numerator, denominator) = if denominator < 0 {
        (-numerator, -denominator)
    } else {
        (numerator, denominator)
    };
    let quotient = numerator.div_euclid(denominator);
    let twice_rest = 2 * numerator.rem_euclid(denominator);
    if twice_rest > denominator || (twice_rest == denominator && quotient % 2 != 0) {
        quotient + 1
    } else {
        quotient
    }
}

#[test]
fn every_program_runs_and_prints_its_recorded_output() {
    let programs = names_with(".papx");
    assert!(!programs.is_empty(), "no programs found");
    for program in &programs {
        let scratch = Scratch::new();
        copy_programs_into(&scratch);
        let ran = pappaya(&["run", program], scratch.dir());
        assert_eq!(
            (ran.code, ran.stdout, ran.stderr),
            (Some(0), recorded(stem(program)), String::new()),
            "{program}"
        );
    }
}

fn check_json_refusal(refusal: &JsonRefusal, printed: &str, readme: &str) {
    let file = refusal.file;
    assert!(
        printed.starts_with(refusal.reason),
        "{file} must be refused for {}: {printed}",
        refusal.reason
    );
    let bytes = fs::read(programs_dir().join(file)).expect("a refusal file");
    let valid = serde_json::from_slice::<serde_json::Value>(&bytes).is_ok();
    assert_eq!(
        valid,
        refusal.kind == JsonKind::OutsideSubset,
        "{file} must be {} by serde_json",
        refusal.kind.name()
    );
    let content = String::from_utf8(bytes).expect("a UTF-8 refusal file");
    let offset = printed
        .rsplit_once(" at ")
        .and_then(|(_, at)| at.parse::<usize>().ok());
    match (refusal.prints_offset, offset) {
        (true, Some(at)) => {
            let from: String = content.chars().skip(at).collect();
            assert!(
                from.starts_with(refusal.text),
                "{file} at {at} must hold {:?}",
                refusal.text
            );
        }
        (false, None) => assert!(
            content.contains(refusal.text),
            "{file} must hold {:?}",
            refusal.text
        ),
        (expected, _) => panic!("{file}: an offset expected: {expected}, but it printed {printed}"),
    }
    let label = refusal.kind.readme_label();
    let row = format!("| `{file}` | 25 | {label}");
    assert!(readme.contains(&row), "the programs README must say: {row}");
}

#[test]
fn the_json_reader_refuses_every_refusal_file_and_exits_1_on_failure() {
    let output = recorded(JSON_PROGRAM);
    let files: BTreeSet<String> = names_with(".json")
        .into_iter()
        .filter(|name| name.starts_with(JSON_REFUSAL_PREFIX))
        .collect();
    let reasons: BTreeMap<&str, &str> = output
        .lines()
        .filter_map(|line| line.split_once(": refused: "))
        .collect();
    let expected: BTreeSet<String> = JSON_REFUSALS
        .iter()
        .map(|refusal| refusal.file.to_owned())
        .collect();
    assert_eq!(files, expected, "the refusal files");
    assert_eq!(reasons.len(), JSON_REFUSALS.len(), "{output}");
    let readme = fs::read_to_string(programs_dir().join("README.md")).expect("the programs README");
    for refusal in &JSON_REFUSALS {
        check_json_refusal(refusal, reasons[refusal.file], &readme);
    }
    let readme_count = format!("on {} refusal cases", number_in_words(files.len() as i128));
    assert!(
        readme.contains(&readme_count),
        "the programs README must say: {readme_count}"
    );
    let nouns_of = |kind: JsonKind| -> Vec<String> {
        JSON_REFUSALS
            .iter()
            .filter(|refusal| refusal.kind == kind)
            .map(|refusal| format!("a {}", refusal.noun))
            .collect()
    };
    let [first_kind, second_kind] = JSON_KIND_ORDER;
    let readme_split = format!(
        "{} cases are {} and {} are {}.",
        capitalised(number_in_words(nouns_of(first_kind).len() as i128)),
        first_kind.name(),
        number_in_words(nouns_of(second_kind).len() as i128),
        second_kind.name()
    );
    assert!(
        readme.contains(&readme_split),
        "the programs README must say: {readme_split}"
    );
    let missing = Scratch::new();
    copy_programs_into(&missing);
    fs::remove_file(missing.dir().join(JSON_GOOD_FILE)).expect("remove the good file");
    let ran = pappaya(&["run", &format!("{JSON_PROGRAM}.papx")], missing.dir());
    assert_eq!(
        (ran.code, ran.stdout.as_str(), ran.stderr.trim_end()),
        (
            Some(1),
            "",
            format!("error: cannot read {JSON_GOOD_FILE}").as_str()
        )
    );
    for file in JSON_OVERFLOW_FILES {
        let overflow = format!("{file}: not summed: {JSON_OVERFLOW_REASON}");
        assert!(
            output.lines().any(|line| line == overflow),
            "missing {overflow}"
        );
        let text = fs::read_to_string(programs_dir().join(file)).expect("an overflow file");
        let document: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
        assert!(
            ["open", "closed"]
                .iter()
                .all(|flag| document[flag].is_boolean()),
            "{file}"
        );
    }
    let good = fs::read_to_string(programs_dir().join(JSON_GOOD_FILE)).expect("the good file");
    for accepted in ACCEPTED_IN_GOOD_FILE {
        assert!(
            good.contains(accepted),
            "{JSON_GOOD_FILE} must use {accepted}"
        );
    }
    let document: serde_json::Value = serde_json::from_str(&good).expect("valid JSON");
    let flags: Vec<bool> = ["open", "closed"]
        .iter()
        .map(|name| document[name].as_bool().expect("a flag"))
        .collect();
    assert_eq!(flags, [true, false], "{JSON_GOOD_FILE}");
    let orders = document["orders"].as_array().expect("orders");
    let items: Vec<String> = orders
        .iter()
        .map(|order| {
            let item = order["item"].as_str().expect("an item");
            let mut quoted = String::from("\"");
            for c in item.chars() {
                match c {
                    '"' => quoted.push_str("\\\""),
                    '\\' => quoted.push_str("\\\\"),
                    '\n' => quoted.push_str("\\n"),
                    '\t' => quoted.push_str("\\t"),
                    other => quoted.push(other),
                }
            }
            quoted.push('"');
            quoted
        })
        .collect();
    let total: i64 = orders
        .iter()
        .map(|order| {
            order["cents"].as_i64().expect("cents")
                * order["quantity"].as_i64().expect("a quantity")
        })
        .sum();
    let summary = format!(
        "{JSON_GOOD_FILE}: {{\"open\": {}, \"closed\": {}, \"items\": [{}], \"total_cents\": {total}}}",
        flags[0],
        flags[1],
        items.join(", ")
    );
    assert!(
        output.lines().any(|line| line == summary),
        "the JSON program must print: {summary}"
    );
    let first = files.iter().next().expect("a refusal file");
    for (case, replacement) in [("orders", Some(JSON_GOOD_FILE)), ("empty", None)] {
        let accepted = Scratch::new();
        copy_programs_into(&accepted);
        match replacement {
            Some(good) => {
                fs::copy(accepted.dir().join(good), accepted.dir().join(first))
                    .expect("a readable case");
            }
            None => fs::write(accepted.dir().join(first), "{}").expect("an empty object"),
        }
        let ran = pappaya(&["run", &format!("{JSON_PROGRAM}.papx")], accepted.dir());
        assert_eq!(ran.code, Some(1), "{case}: {ran:?}");
        assert!(
            ran.stderr.contains(&format!(
                "{first} was parsed, but the reader should refuse it"
            )),
            "{case}: {}",
            ran.stderr
        );
    }
    let gone = Scratch::new();
    copy_programs_into(&gone);
    fs::remove_file(gone.dir().join(first)).expect("remove a refusal file");
    let ran = pappaya(&["run", &format!("{JSON_PROGRAM}.papx")], gone.dir());
    assert_eq!(
        (ran.code, ran.stderr.trim_end()),
        (Some(1), format!("error: cannot read {first}").as_str()),
        "{ran:?}"
    );
}

#[test]
fn every_file_in_the_programs_folder_checks_out_with_lf_line_ends() {
    let names: Vec<String> = fs::read_dir(programs_dir())
        .expect("the programs folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .into_string()
                .expect("a UTF-8 name")
        })
        .collect();
    let declared =
        fs::read_to_string(programs_dir().join(".gitattributes")).expect("the attributes");
    assert_eq!(
        declared.lines().collect::<Vec<_>>(),
        LINE_END_DECLARATIONS,
        "the programs folder's .gitattributes"
    );
    for name in &names {
        let bytes = fs::read(programs_dir().join(name)).expect("a file");
        assert_eq!(bytes.contains(&b'\r'), name == RAW_BYTES_FIXTURE, "{name}");
    }
    let in_git = Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(programs_dir())
        .output()
        .is_ok_and(|ran| ran.status.success());
    if !in_git {
        return;
    }
    let checked = Command::new("git")
        .args(["check-attr", "text", "eol", "--"])
        .args(&names)
        .current_dir(programs_dir())
        .output()
        .expect("git runs");
    assert!(checked.status.success(), "{checked:?}");
    let attributes = text(&checked.stdout);
    for name in &names {
        let of = |attribute: &str| {
            let prefix = format!("{name}: {attribute}: ");
            attributes
                .lines()
                .find_map(|line| line.strip_prefix(&prefix))
                .unwrap_or_else(|| panic!("git names no {attribute} for {name}"))
                .to_owned()
        };
        let expected = if name == RAW_BYTES_FIXTURE {
            ("unset", "unset")
        } else {
            ("set", "lf")
        };
        assert_eq!(
            (of("text").as_str(), of("eol").as_str()),
            expected,
            "{name} must check out byte for byte"
        );
    }
}

#[test]
fn the_matrix_refusals_are_the_named_ones() {
    let matrix = recorded("04-matrix-multiply");
    assert_eq!(
        matrix.matches("Err(").count(),
        MATRIX_REFUSALS.len(),
        "{matrix}"
    );
    for why in MATRIX_REFUSALS {
        let refusal = format!("Err(\"{why}\")");
        assert!(matrix.contains(&refusal), "04 must print {refusal}");
    }
}

#[test]
fn the_none_cases_are_the_named_ones() {
    let source = fs::read_to_string(programs_dir().join("27-mean-and-deviation.papx"))
        .expect("the statistics program");
    for case in STATISTICS_NONE_CASES {
        assert!(source.contains(case), "27 must compute {case}");
    }
    let statistics = recorded("27-mean-and-deviation");
    assert_eq!(
        statistics.matches("None").count(),
        STATISTICS_NONE_CASES.len(),
        "{statistics}"
    );
}

#[test]
fn the_programs_readme_matches_its_programs() {
    let readme = fs::read_to_string(programs_dir().join("README.md")).expect("the programs README");
    for stated in [
        format!("(1, 1, 0) prints `{SQRT_2:?}`"),
        format!(
            "the near-tie (2⁵³ + 2, 2²⁷, 2) prints `{NEAR_TIE_PRINTED:?}`, one unit above the correctly rounded `{NEAR_TIE_ROUNDED:?}`"
        ),
        format!(
            "within {} in the last place of the correctly rounded distance",
            units_in_words(MAX_DISTANCE_UNITS)
        ),
        outside_group_rule(),
    ] {
        assert!(
            readme.contains(&stated),
            "the programs README must say: {stated}"
        );
    }
    let sequence = fibonacci_numbers_in_an_int();
    let count = sequence.len();
    let last = sequence[count - 1];
    let every: Vec<String> = sequence.iter().map(i64::to_string).collect();
    for fibonacci in [
        format!("{count} fibonacci numbers fit in an Int; the last is {last}"),
        format!("every fibonacci number in an Int: {}", every.join(" ")),
    ] {
        assert!(
            recorded("17-iterators")
                .lines()
                .any(|line| line == fibonacci),
            "17 must print: {fibonacci}"
        );
    }
    let largest = largest_factorial_checked_in_rust(&recorded("06-big-factorial"));
    let ties: Vec<String> = SMALL_TIES
        .iter()
        .map(|(numerator, denominator)| format!("`{numerator}/{denominator}`"))
        .collect();
    let (last_tie, rest) = ties.split_last().expect("small ties");
    let (a, b, c) = CANCELLING_QUADRATIC;
    let (_, roots) = reference_solution(a, b, c);
    let small_root = roots
        .iter()
        .min_by(|x, y| x.abs().total_cmp(&y.abs()))
        .expect("a small root");
    let years = MONTHS / MONTHS_PER_YEAR;
    for line in [
        format!("all {count} Fibonacci numbers that fit in an Int"),
        format!("{largest}! as a list of decimal digits"),
        format!("Ties {} and {last_tie}", rest.join(", ")),
        format!("`solve({a:.1}, {b:.1}, {c:.1})` gives `{small_root:?}`"),
        format!(
            "{}% a year compounded monthly for {} years on {}",
            BASIS_POINTS_PER_YEAR as f64 / 100.0,
            number_in_words(years),
            dollars_with_commas(PRINCIPAL_CENTS)
        ),
    ] {
        assert!(
            readme.contains(&line),
            "the programs README must say: {line}"
        );
    }
}

#[test]
fn every_time_limit_stated_is_the_one_the_test_uses() {
    let places = [
        (
            "the programs README",
            fs::read_to_string(programs_dir().join("README.md")).expect("the programs README"),
        ),
        (
            "the tests README",
            fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/README.md"))
                .expect("the tests README"),
        ),
    ];
    for (place, text) in &places {
        let stated: Vec<&str> = text
            .match_indices(TIME_LIMIT_ENDING)
            .map(|(at, _)| {
                text[..at]
                    .rsplit(' ')
                    .next()
                    .expect("rsplit yields at least one piece")
            })
            .collect();
        assert!(!stated.is_empty(), "{place}");
        for seconds in stated {
            assert_eq!(seconds, LIMIT.as_secs().to_string(), "{place}");
        }
    }
}

#[test]
fn the_flag_counter_follows_the_name_grammar() {
    for flag in [
        "while isReady {",
        "while _ready {",
        "while ready2 {",
        "while r {",
    ] {
        assert!(is_flag_loop(flag), "{flag}");
    }
    for other in [
        "while true {",
        "while false {",
        "while _ {",
        "while Ready {",
        "while i < n {",
        "while 2 {",
    ] {
        assert!(!is_flag_loop(other), "{other}");
    }
}

fn fibonacci_numbers_in_an_int() -> Vec<i64> {
    let mut sequence = vec![0_i64, 1];
    while let Some(after) = sequence[sequence.len() - 2].checked_add(sequence[sequence.len() - 1]) {
        sequence.push(after);
    }
    sequence
}

fn binary_exponent(value: f64) -> i32 {
    let bits = value.abs().to_bits();
    let stored = (bits >> 52) as i32;
    if stored == 0 {
        63 - bits.leading_zeros() as i32 - 1074
    } else {
        stored - 1023
    }
}

fn papx_float(value: f64) -> String {
    if value == 0.0 {
        return "0.0".to_owned();
    }
    let exponent = binary_exponent(value);
    let mantissa = value / power_of_two(exponent);
    assert_eq!(mantissa * power_of_two(exponent), value, "{value:e}");
    format!("({mantissa:?} * power_of_two({exponent}))")
}

fn sweep_exponents() -> Vec<i32> {
    let mut exponents: Vec<i32> = SWEEP_DOMAIN.step_by(SWEEP_STEP).collect();
    exponents.extend(SWEEP_EDGES);
    exponents.sort_unstable();
    exponents.dedup();
    exponents
}

fn solve_exponents() -> Vec<i32> {
    sweep_exponents()
        .into_iter()
        .step_by(SWEEP_QUADRATIC_THIN)
        .collect()
}

fn in_domain(value: f64) -> bool {
    value == 0.0 || (value.is_normal() && SWEEP_DOMAIN.contains(&binary_exponent(value)))
}

struct Draws(u64);

impl Draws {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % bound
    }

    fn signed(&mut self, magnitude: f64) -> f64 {
        if self.below(2) == 0 {
            magnitude
        } else {
            -magnitude
        }
    }

    fn signed_float_at(&mut self, exponent: i32) -> f64 {
        let sign = self.signed(1.0);
        sign * self.float_at(exponent)
    }

    fn float_at(&mut self, exponent: i32) -> f64 {
        let fraction = ((self.0 >> 11) ^ (self.below(1 << 30) as u64)) & ((1 << 52) - 1);
        ((fraction | (1 << 52)) as f64) * power_of_two(exponent - 52)
    }
}

fn run_with_main(program: &str, results: &str, calls: &[String]) -> String {
    let source =
        fs::read_to_string(programs_dir().join(format!("{program}.papx"))).expect("a program");
    let body = &source[..source.find("function main(").expect("a main")];
    let scratch = Scratch::new();
    copy_programs_into(&scratch);
    let harness = format!(
        "{body}function main() -> List[{results}] {{\n    return [\n        {}\n    ];\n}}\n",
        calls.join(",\n        ")
    );
    scratch.file("sweep.papx", &harness);
    let ran = pappaya(&["run", "sweep.papx"], scratch.dir());
    assert_eq!((ran.code, ran.stderr.as_str()), (Some(0), ""), "{program}");
    ran.stdout
}

fn two_sum_is_exact(a: f64, b: f64) -> bool {
    let sum = a + b;
    let b_part = sum - a;
    sum.is_finite() && (a - (sum - b_part)) + (b - b_part) == 0.0
}

fn product_is_exact(a: f64, b: f64) -> bool {
    let product = a * b;
    product.is_normal() && a.mul_add(b, -product) == 0.0
}

fn decoded(value: f64) -> (i128, i32) {
    assert!(value.is_normal(), "{value:e}");
    let bits = value.to_bits();
    let mantissa = ((bits & ((1 << 52) - 1)) | (1 << 52)) as i128;
    let exponent = ((bits >> 52) & 0x7ff) as i32 - 1075;
    (if value < 0.0 { -mantissa } else { mantissa }, exponent)
}

fn mean_is_within(values: &[f64], got: f64, units: u64) -> bool {
    let (off, unit) = mean_error(values, got);
    off <= units as i128 * unit
}

fn mean_is_nearer_than_half_a_unit(values: &[f64], got: f64) -> bool {
    let (off, unit) = mean_error(values, got);
    2 * off < unit
}

fn mean_error(values: &[f64], got: f64) -> (i128, i128) {
    let parts: Vec<(i128, i32)> = values.iter().map(|v| decoded(*v)).collect();
    let (got_mantissa, got_exponent) = decoded(got);
    let base = parts
        .iter()
        .map(|(_, exponent)| *exponent)
        .chain([got_exponent])
        .min()
        .expect("a value");
    let shifted = |mantissa: i128, exponent: i32| {
        assert!(exponent - base <= 68, "{values:?}");
        mantissa << (exponent - base)
    };
    let total: i128 = parts.iter().map(|(m, e)| shifted(*m, *e)).sum();
    let count = values.len() as i128;
    let off = (count * shifted(got_mantissa, got_exponent) - total).abs();
    (off, count * shifted(1, got_exponent))
}

#[test]
fn the_sweep_covers_every_selected_exponent_and_edge() {
    let exponents = sweep_exponents();
    assert_eq!(exponents.first(), Some(SWEEP_DOMAIN.start()));
    assert_eq!(exponents.last(), Some(SWEEP_DOMAIN.end()));
    assert!(SWEEP_EDGES.iter().all(|edge| exponents.contains(edge)));
    assert_eq!(exponents.len(), SWEEP_EXPONENT_COUNT);
    assert_eq!(solve_exponents().len(), SWEEP_SOLVE_EXPONENT_COUNT);
    let start = *SWEEP_DOMAIN.start();
    let selected: Vec<i32> = SWEEP_DOMAIN
        .filter(|e| (e - start) % SWEEP_STEP as i32 == 0 || SWEEP_EDGES.contains(e))
        .collect();
    assert_eq!(exponents, selected, "the whole selected sequence");
    let for_solve: Vec<i32> = selected
        .iter()
        .enumerate()
        .filter(|(at, _)| at % SWEEP_QUADRATIC_THIN == 0)
        .map(|(_, e)| *e)
        .collect();
    assert_eq!(solve_exponents(), for_solve, "the whole sequence for solve");
}

#[test]
fn the_float_witnesses_match_their_reference_values() {
    let [x, y, z] = NEAR_MAXIMUM_POINT;
    assert!(!in_domain(x), "{x:e}");
    assert_eq!(x.hypot(y).hypot(z), f64::MAX, "{NEAR_MAXIMUM_POINT:?}");
    let origin = "Point { x: 0.0, y: 0.0, z: 0.0 }";
    let point = |a: f64, b: f64, c: f64| {
        format!(
            "distance({origin}, Point {{ x: {}, y: {}, z: {} }})",
            papx_float(a),
            papx_float(b),
            papx_float(c)
        )
    };
    let top = power_of_two(1023);
    let [sx, sy, sz] = [x / top, y / top, z / top];
    let scaled_sum = format!("{sx:?} * {sx:?} + {sy:?} * {sy:?} + {sz:?} * {sz:?}");
    let printed = numbers_in(&run_with_main(
        "02-distance",
        "Float",
        &[
            point(x, y, z),
            format!("distance_root({sx:?}, {sy:?}, {sz:?})"),
            format!("square_root({scaled_sum})"),
            format!("{} * square_root({scaled_sum})", papx_float(top)),
            point(f64::MAX, f64::MAX, 0.0),
            point(f64::MAX, 1.0, 0.0),
            point(1.0, 1.0, 0.0),
        ],
    ));
    let [
        distance,
        root,
        uncorrected_root,
        rescaled_uncorrected,
        both_largest,
        largest_and_one,
        unit_diagonal,
    ] = printed[..]
    else {
        panic!("seven numbers: {printed:?}");
    };
    assert_eq!(
        distance.to_bits(),
        f64::MAX.to_bits(),
        "{NEAR_MAXIMUM_POINT:?}"
    );
    assert_eq!(correctly_rounded_distance(NEAR_MAXIMUM_POINT), f64::MAX);
    assert_eq!(root.to_bits(), 2.0_f64.next_down().to_bits());
    assert_eq!(
        uncorrected_root.to_bits(),
        2.0_f64.to_bits(),
        "{scaled_sum}"
    );
    assert_eq!(rescaled_uncorrected, f64::INFINITY, "{scaled_sum}");
    assert_eq!(both_largest, f64::INFINITY);
    assert_eq!(f64::MAX.hypot(f64::MAX), f64::INFINITY);
    assert_eq!(largest_and_one.to_bits(), f64::MAX.to_bits());
    assert_eq!(f64::MAX.hypot(1.0), f64::MAX);
    assert_eq!(unit_diagonal.to_bits(), SQRT_2.to_bits());
    let list = |values: &[f64]| {
        values
            .iter()
            .map(|v| papx_float(*v))
            .collect::<Vec<String>>()
            .join(", ")
    };
    let printed = numbers_in(&run_with_main(
        "27-mean-and-deviation",
        "Option[Float]",
        &[
            format!("mean([{}])", list(&MEAN_ONE_UNIT_WITNESS)),
            format!("sample_deviation([{}])", list(&ADJACENT_SAMPLE)),
        ],
    ));
    let [mean, deviation] = printed[..] else {
        panic!("two numbers: {printed:?}");
    };
    assert_eq!(mean, MEAN_ONE_UNIT_PRINTED);
    assert!(!mean_is_within(&MEAN_ONE_UNIT_WITNESS, mean, 0));
    assert!(mean_is_within(&MEAN_ONE_UNIT_WITNESS, mean, 1));
    assert!(
        mean_is_nearer_than_half_a_unit(&MEAN_ONE_UNIT_WITNESS, MEAN_ONE_UNIT_REFERENCE),
        "{MEAN_ONE_UNIT_WITNESS:?}"
    );
    assert!(!mean_is_nearer_than_half_a_unit(
        &MEAN_ONE_UNIT_WITNESS,
        mean
    ));
    assert_eq!(units_apart(mean, MEAN_ONE_UNIT_REFERENCE), 1);
    assert_eq!(deviation, ADJACENT_DEVIATION_PRINTED);
    assert_eq!(units_apart(deviation, FRAC_1_SQRT_2), 1);
}

#[test]
fn the_distance_reference_is_correctly_rounded() {
    let mut draws = Draws(3);
    for _ in 0..SWEEP_RANDOM_POINTS {
        let point = [(); 3].map(|()| draws.below(SMALL_WHOLE_SIDE) as f64);
        let [x, y, z] = point;
        assert_eq!(
            correctly_rounded_distance(point),
            (x * x + y * y + z * z).sqrt(),
            "{point:?}"
        );
    }
    assert_eq!(correctly_rounded_distance([3.0, 4.0, 0.0]), 5.0);
    assert_eq!(correctly_rounded_distance([1.0, 1.0, 0.0]), SQRT_2);
    assert_eq!(
        correctly_rounded_distance(ROUNDED_WITNESS),
        ROUNDED_WITNESS_DISTANCE
    );
    assert_eq!(
        correctly_rounded_distance(EXACT_TIE_WITNESS),
        EXACT_TIE_WITNESS[0],
        "{EXACT_TIE_WITNESS:?}"
    );
    assert_eq!(
        NEAR_TIE_WITNESS,
        [power_of_two(53) + 2.0, power_of_two(27), 2.0]
    );
    let upper_midpoint = (1_u128 << 53) + 3;
    let rounded = upper_midpoint - 1;
    assert_eq!(
        squares_against(NEAR_TIE_WITNESS, (upper_midpoint, 0)),
        std::cmp::Ordering::Less,
        "{NEAR_TIE_WITNESS:?}"
    );
    assert_eq!(
        squares_against(NEAR_TIE_WITNESS, (rounded, 0)),
        std::cmp::Ordering::Greater,
        "{NEAR_TIE_WITNESS:?}"
    );
    assert_eq!(
        correctly_rounded_distance(NEAR_TIE_WITNESS),
        NEAR_TIE_ROUNDED
    );
    assert!(lies_near_the_midpoint_above_its_largest(NEAR_TIE_WITNESS));
    assert!(!lies_near_the_midpoint_above_its_largest(ROUNDED_WITNESS));
    assert!(!lies_near_the_midpoint_above_its_largest([3.0, 4.0, 0.0]));
}

#[derive(Default)]
struct DistanceGroups {
    one_axis: Vec<[f64; 3]>,
    witnesses: Vec<[f64; 3]>,
    corners: Vec<[f64; 3]>,
    random: Vec<[f64; 3]>,
    one_exponent: Vec<[f64; 3]>,
    close: Vec<[f64; 3]>,
    equal: Vec<[f64; 3]>,
    near_ties: Vec<[f64; 3]>,
}

fn distance_sweep_groups() -> DistanceGroups {
    let exponents = sweep_exponents();
    let mut groups = DistanceGroups {
        one_axis: exponents
            .iter()
            .map(|exponent| [power_of_two(*exponent), 0.0, 0.0])
            .collect(),
        witnesses: DISTANCE_WITNESSES.to_vec(),
        near_ties: vec![NEAR_TIE_WITNESS],
        ..DistanceGroups::default()
    };
    let largest = f64::from_bits(power_of_two(SWEEP_DOMAIN.end() + 1).to_bits() - 1);
    let smallest = power_of_two(*SWEEP_DOMAIN.start());
    groups.corners = vec![
        [largest, -largest, largest],
        [smallest, smallest, -smallest],
        [largest, smallest, 0.0],
    ];
    let mut draws = Draws(1);
    for _ in 0..SWEEP_RANDOM_POINTS {
        let mut point = [0.0; 3];
        for component in &mut point {
            if draws.below(5) > 0 {
                let exponent = exponents[draws.below(exponents.len())];
                *component = draws.signed_float_at(exponent);
            }
        }
        groups.random.push(point);
    }
    for _ in 0..SWEEP_SHAPE_POINTS {
        let exponent = exponents[draws.below(exponents.len())];
        groups
            .one_exponent
            .push([(); 3].map(|()| draws.signed_float_at(exponent)));
        let close = [(); 3].map(|()| {
            let below = draws.below(SWEEP_CLOSE_SPREAD as usize + 1) as i32;
            (exponent - below).max(*SWEEP_DOMAIN.start())
        });
        groups.close.push(close.map(|at| draws.signed_float_at(at)));
        let equal = draws.float_at(exponent);
        groups.equal.push([(); 3].map(|()| draws.signed(equal)));
        groups.near_ties.push(near_tie(&mut draws, &exponents));
    }
    groups
}

fn exponents_of(point: &[f64; 3]) -> Vec<i32> {
    point
        .iter()
        .filter(|c| **c != 0.0)
        .map(|c| binary_exponent(*c))
        .collect()
}

fn lies_near_the_midpoint_above_its_largest(point: [f64; 3]) -> bool {
    let largest = point.iter().fold(0.0_f64, |top, c| top.max(c.abs()));
    let (mantissa, exponent) = decoded(largest);
    let middle = ((2 * mantissa + 1) as u128) << NEAR_TIE_WIDTH_BITS;
    let at = exponent - 1 - NEAR_TIE_WIDTH_BITS as i32;
    squares_against(point, (middle - 1, at)).is_gt()
        && squares_against(point, (middle + 1, at)).is_lt()
}

fn checked_distance_points() -> (Vec<[f64; 3]>, Vec<[f64; 3]>) {
    let groups = distance_sweep_groups();
    let shape = SWEEP_SHAPE_POINTS;
    assert_eq!(groups.one_axis.len(), sweep_exponents().len());
    assert_eq!(
        groups.one_axis.iter().find(|p| exponents_of(p).len() != 1),
        None
    );
    assert_eq!(groups.witnesses, DISTANCE_WITNESSES);
    assert_eq!(groups.corners.len(), CORNER_POINTS);
    let top = power_of_two(SWEEP_DOMAIN.end() + 1).next_down();
    let bottom = power_of_two(*SWEEP_DOMAIN.start());
    assert!(in_domain(top) && !in_domain(top.next_up()), "{top:e}");
    assert!(
        in_domain(bottom) && !in_domain(bottom.next_down()),
        "{bottom:e}"
    );
    let edges: Vec<f64> = groups.corners.iter().flatten().map(|c| c.abs()).collect();
    assert_eq!(edges.iter().find(|c| ![0.0, top, bottom].contains(c)), None);
    assert_eq!(
        [top, bottom].map(|edge| edges.contains(&edge)),
        [true, true],
        "{edges:?}"
    );
    assert_eq!(groups.random.len(), SWEEP_RANDOM_POINTS);
    let drawn: Vec<f64> = groups
        .random
        .iter()
        .flatten()
        .copied()
        .filter(|c| *c != 0.0)
        .collect();
    let sampled = sweep_exponents();
    assert_eq!(
        drawn
            .iter()
            .find(|c| !c.is_normal() || !sampled.contains(&binary_exponent(**c))),
        None
    );
    let signs: BTreeSet<bool> = drawn.iter().map(|c| c.is_sign_negative()).collect();
    assert_eq!(signs, BTreeSet::from([false, true]));
    let random_exponents: BTreeSet<i32> = drawn.iter().map(|c| binary_exponent(*c)).collect();
    assert!(random_exponents.len() > 1, "{random_exponents:?}");
    assert_eq!(groups.one_exponent.len(), shape);
    assert_eq!(
        groups.one_exponent.iter().find(|p| {
            let found = exponents_of(p);
            found.len() != 3 || found.iter().any(|e| *e != found[0])
        }),
        None
    );
    assert_eq!(groups.close.len(), shape);
    assert_eq!(
        groups.close.iter().find(|p| {
            let found = exponents_of(p);
            let top = found.iter().max().expect("an exponent");
            let bottom = found.iter().min().expect("an exponent");
            found.len() != 3 || top - bottom > SWEEP_CLOSE_SPREAD
        }),
        None
    );
    assert_eq!(groups.equal.len(), shape);
    assert_eq!(
        groups
            .equal
            .iter()
            .find(|p| p[0] == 0.0 || p.iter().any(|c| c.abs() != p[0].abs())),
        None
    );
    assert_eq!(groups.near_ties.len(), shape + 1);
    assert_eq!(
        groups
            .near_ties
            .iter()
            .find(|p| !lies_near_the_midpoint_above_its_largest(**p)),
        None
    );
    let points = [
        groups.one_axis,
        groups.witnesses,
        groups.corners,
        groups.random,
        groups.one_exponent,
        groups.close,
        groups.equal,
        groups.near_ties.clone(),
    ]
    .concat();
    (points, groups.near_ties)
}

fn near_tie(draws: &mut Draws, exponents: &[i32]) -> [f64; 3] {
    loop {
        let leg = NEAR_TIE_LEG + draws.below(NEAR_TIE_LEG as usize / 4) as u64;
        let other = 1 + draws.below(leg as usize - 1) as u64;
        let squares = u128::from(leg).pow(2) + u128::from(other).pow(2);
        let offset =
            draws.below(2 * NEAR_TIE_OFFSETS as usize + 1) as i128 - i128::from(NEAR_TIE_OFFSETS);
        let middle = ((squares as i128 + 1) / 2 + offset) | 1;
        let top = 1_i128 << NEAR_TIE_TOP_EXPONENT;
        if middle <= top / 2 || middle >= top {
            continue;
        }
        let exponent = exponents[draws.below(exponents.len())];
        let scale = power_of_two(exponent - NEAR_TIE_TOP_EXPONENT);
        let point =
            [(middle - 1) as f64, leg as f64, other as f64].map(|c| draws.signed(c * scale));
        if point.iter().all(|c| in_domain(*c)) {
            return point;
        }
    }
}

#[test]
fn distance_is_within_its_stated_units_of_the_correctly_rounded_distance_over_its_domain() {
    let (points, near_ties) = checked_distance_points();
    let shapes = 3 * SWEEP_SHAPE_POINTS + SWEEP_SHAPE_POINTS + 1;
    assert_eq!(
        points.len(),
        sweep_exponents().len()
            + DISTANCE_WITNESSES.len()
            + CORNER_POINTS
            + SWEEP_RANDOM_POINTS
            + shapes
    );
    assert!(points.iter().flatten().all(|c| in_domain(*c)));
    let calls: Vec<String> = points
        .iter()
        .map(|[x, y, z]| {
            format!(
                "distance(Point {{ x: 0.0, y: 0.0, z: 0.0 }}, Point {{ x: {}, y: {}, z: {} }})",
                papx_float(*x),
                papx_float(*y),
                papx_float(*z)
            )
        })
        .collect();
    let printed = numbers_in(&run_with_main("02-distance", "Float", &calls));
    assert_eq!(printed.len(), points.len());
    let mut worst = 0;
    let mut near_tie_misses = 0;
    for (got, point) in printed.iter().zip(&points) {
        let reference = correctly_rounded_distance(*point);
        let off = units_apart(*got, reference);
        assert!(
            off <= MAX_DISTANCE_UNITS,
            "{point:?} gives {got:e}, correctly rounded {reference:e}"
        );
        worst = worst.max(off);
        if point.iter().filter(|c| **c == 0.0).count() >= 2 {
            assert_eq!(*got, reference, "{point:?}");
        }
        if *point == NEAR_TIE_WITNESS {
            assert_eq!((*got, reference), (NEAR_TIE_PRINTED, NEAR_TIE_ROUNDED));
        }
        if near_ties.contains(point) {
            near_tie_misses += usize::from(off > 0);
        } else {
            assert_eq!(*got, reference, "{point:?}");
        }
    }
    assert_eq!(worst, MAX_DISTANCE_UNITS);
    assert_eq!(near_tie_misses, NEAR_TIE_MISSES);
}

fn wide(value: u128, shift: u32) -> Vec<u64> {
    let (word, bit) = (shift as usize / 64, shift % 64);
    let mut limbs = vec![0_u64; word + 3];
    for (at, half) in [value as u64, (value >> 64) as u64].into_iter().enumerate() {
        limbs[word + at] |= half << bit;
        if bit > 0 {
            limbs[word + at + 1] |= half >> (64 - bit);
        }
    }
    limbs
}

fn wide_sum(terms: &[(u128, i32)], base: i32) -> Vec<u64> {
    let mut total = vec![0_u64];
    for &(value, exponent) in terms {
        let term = wide(
            value,
            u32::try_from(exponent - base).expect("above the base"),
        );
        total.resize(total.len().max(term.len()) + 1, 0);
        let mut carry = 0_u128;
        for (at, limb) in total.iter_mut().enumerate() {
            let sum = u128::from(*limb) + u128::from(term.get(at).copied().unwrap_or(0)) + carry;
            *limb = sum as u64;
            carry = sum >> 64;
        }
    }
    total
}

fn wide_order(a: &[u64], b: &[u64]) -> std::cmp::Ordering {
    let limb = |limbs: &[u64], at: usize| limbs.get(at).copied().unwrap_or(0);
    (0..a.len().max(b.len()))
        .rev()
        .map(|at| limb(a, at).cmp(&limb(b, at)))
        .find(|order| order.is_ne())
        .unwrap_or(std::cmp::Ordering::Equal)
}

fn squares_against(point: [f64; 3], (mantissa, exponent): (u128, i32)) -> std::cmp::Ordering {
    let squares: Vec<(u128, i32)> = point
        .iter()
        .filter(|c| **c != 0.0)
        .map(|c| {
            let (m, e) = decoded(c.abs());
            ((m as u128).pow(2), 2 * e)
        })
        .collect();
    let midpoint = (mantissa.pow(2), 2 * exponent);
    let base = squares
        .iter()
        .chain([&midpoint])
        .map(|(_, e)| *e)
        .min()
        .expect("a term");
    wide_order(&wide_sum(&squares, base), &wide_sum(&[midpoint], base))
}

fn midpoint_above(value: f64) -> (u128, i32) {
    let (mantissa, exponent) = decoded(value);
    ((2 * mantissa + 1) as u128, exponent - 1)
}

fn midpoint_below(value: f64) -> (u128, i32) {
    let (mantissa, exponent) = decoded(value);
    if mantissa == 1 << 52 {
        ((4 * mantissa - 1) as u128, exponent - 2)
    } else {
        ((2 * mantissa - 1) as u128, exponent - 1)
    }
}

fn even_of(a: f64, b: f64) -> f64 {
    if a.to_bits().is_multiple_of(2) { a } else { b }
}

fn correctly_rounded_distance(point: [f64; 3]) -> f64 {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let [x, y, z] = point;
    if point.iter().filter(|c| **c != 0.0).count() < 2 {
        return x.abs().max(y.abs()).max(z.abs());
    }
    let mut candidate = x.hypot(y).hypot(z);
    loop {
        assert!(candidate.is_normal(), "{point:?}");
        match squares_against(point, midpoint_above(candidate)) {
            Greater => candidate = candidate.next_up(),
            Equal => return even_of(candidate, candidate.next_up()),
            Less => match squares_against(point, midpoint_below(candidate)) {
                Less => candidate = candidate.next_down(),
                Equal => return even_of(candidate, candidate.next_down()),
                Greater => return candidate,
            },
        }
    }
}

#[test]
fn the_quadratic_gives_known_roots_over_its_domain() {
    let mut cases: Vec<QuadraticCase> = Vec::new();
    let exponents = solve_exponents();
    for &a_exponent in &exponents {
        let a = power_of_two(a_exponent);
        for &root_exponent in &exponents {
            let first = power_of_two(root_exponent);
            for gap in SWEEP_ROOT_GAPS {
                for sign in [1.0, -1.0] {
                    let second = sign * power_of_two(root_exponent + gap);
                    if !two_sum_is_exact(first, second) || first + second == 0.0 && gap > 0 {
                        continue;
                    }
                    let sum = first + second;
                    let b = if sum == 0.0 {
                        0.0
                    } else if product_is_exact(a, sum) {
                        -(a * sum)
                    } else {
                        continue;
                    };
                    if !product_is_exact(first, second) || !product_is_exact(a, first * second) {
                        continue;
                    }
                    let c = a * (first * second);
                    let kind = if first == second { "One" } else { "Two" };
                    let mut roots = [first, second];
                    roots.sort_by(f64::total_cmp);
                    cases.push(((a, b, c), kind, roots));
                }
            }
            let real = first;
            let imaginary = power_of_two(root_exponent + 1);
            if product_is_exact(real, real)
                && product_is_exact(imaginary, imaginary)
                && two_sum_is_exact(real * real, imaginary * imaginary)
                && product_is_exact(a, real * real + imaginary * imaginary)
                && product_is_exact(-2.0 * a, real)
            {
                cases.push((
                    (
                        a,
                        -2.0 * a * real,
                        a * (real * real + imaginary * imaginary),
                    ),
                    "NoRealRoots",
                    [real, imaginary],
                ));
            }
        }
        for &b_exponent in &exponents {
            for &c_exponent in &exponents {
                let dominance = 2 * b_exponent - a_exponent - c_exponent;
                let mut roots = [
                    -power_of_two(b_exponent - a_exponent),
                    -power_of_two(c_exponent - b_exponent),
                ];
                if dominance > B_DOMINANCE && roots.iter().all(|r| in_domain(*r)) {
                    roots.sort_by(f64::total_cmp);
                    cases.push((
                        (a, power_of_two(b_exponent), power_of_two(c_exponent)),
                        "Two",
                        roots,
                    ));
                }
            }
        }
    }
    cases.retain(|((a, b, c), _, roots)| {
        [a, b, c].iter().all(|v| in_domain(**v)) && roots.iter().all(|r| in_domain(*r))
    });
    cases.extend([
        (
            ZERO_CONSTANT_QUADRATIC,
            "Two",
            [-ZERO_CONSTANT_QUADRATIC.1, 0.0],
        ),
        ((1.0, 0.0, 0.0), "One", [0.0, 0.0]),
        (
            EXTREME_QUADRATIC,
            "Two",
            [-power_of_two(-1000), power_of_two(-1000)],
        ),
    ]);
    let calls: Vec<String> = cases
        .iter()
        .map(|((a, b, c), _, _)| {
            format!(
                "solve({}, {}, {})",
                papx_float(*a),
                papx_float(*b),
                papx_float(*c)
            )
        })
        .collect();
    let printed = run_with_main("26-quadratic-formula", "Roots", &calls);
    let kinds = variants_in(&printed, "Roots");
    let numbers = numbers_in(&printed);
    assert_eq!(kinds.len(), cases.len());
    let mut unread = numbers.as_slice();
    for (kind, ((a, b, c), want_kind, want)) in kinds.iter().zip(&cases) {
        assert_eq!(kind, want_kind, "({a:e}, {b:e}, {c:e})");
        let count = if kind == "One" { 1 } else { 2 };
        let (got, rest) = unread.split_at(count);
        unread = rest;
        let mut got = if count == 1 {
            [got[0], got[0]]
        } else {
            [got[0], got[1]]
        };
        if kind != "NoRealRoots" {
            got.sort_by(f64::total_cmp);
        }
        let mut want = *want;
        if kind == "One" {
            want = [want[0], want[0]];
        }
        assert_eq!(got, want, "({a:e}, {b:e}, {c:e})");
    }
    assert!(cases.len() >= SWEEP_MINIMUM_CASES, "{} cases", cases.len());
    for kind in ["One", "Two", "NoRealRoots"] {
        assert!(
            cases.iter().filter(|(_, want, _)| *want == kind).count() >= SWEEP_MINIMUM_PER_KIND,
            "{kind}"
        );
    }
}

#[test]
fn mean_and_deviation_are_within_their_stated_units_over_their_domain() {
    let mut samples: Vec<(Vec<f64>, Option<f64>)> = Vec::new();
    for exponent in sweep_exponents() {
        for mantissa in SWEEP_MANTISSAS {
            let value = mantissa * power_of_two(exponent);
            for count in [2, 3, 7] {
                samples.push((vec![value; count], Some(0.0)));
            }
            for below in SWEEP_SPREADS {
                let spread = power_of_two(exponent - below);
                let (low, high) = (value - spread, value + spread);
                if value - low == spread && high - value == spread && in_domain(high) {
                    samples.push((vec![low, value, high], Some(spread)));
                }
            }
            let next = f64::from_bits(value.to_bits() + 1);
            if in_domain(next) {
                samples.push((vec![value, next], Some((next - value) * FRAC_1_SQRT_2)));
            }
        }
    }
    samples.push((ADJACENT_SAMPLE.to_vec(), Some(FRAC_1_SQRT_2)));
    samples.push((POSITIVE_MEAN_WITNESS.to_vec(), None));
    let exponents = sweep_exponents();
    let mut draws = Draws(7);
    for _ in 0..SWEEP_RANDOM_SAMPLES {
        let top = SWEEP_DOMAIN.end() - SWEEP_SAMPLE_SPREAD;
        let usable: Vec<i32> = exponents.iter().copied().filter(|e| *e <= top).collect();
        let base = usable[draws.below(usable.len())];
        let sign = if draws.below(2) == 0 { 1.0 } else { -1.0 };
        let count = [2, 3, 4, 7][draws.below(4)];
        let values = (0..count)
            .map(|_| {
                let spread = draws.below(SWEEP_SAMPLE_SPREAD as usize + 1) as i32;
                sign * draws.float_at(base + spread)
            })
            .collect();
        samples.push((values, None));
    }
    for _ in 0..SWEEP_SHAPE_POINTS {
        let base = exponents[draws.below(exponents.len())];
        let sign = draws.signed(1.0);
        let count = SWEEP_CLOSE_COUNTS[draws.below(SWEEP_CLOSE_COUNTS.len())];
        let values = (0..count)
            .map(|_| {
                let below = draws.below(SWEEP_CLOSE_SPREAD as usize + 1) as i32;
                sign * draws.float_at((base - below).max(*SWEEP_DOMAIN.start()))
            })
            .collect();
        samples.push((values, None));
    }
    samples.retain(|(values, _)| values.iter().all(|v| in_domain(*v)));
    let mut calls = Vec::new();
    for (values, _) in &samples {
        let list: Vec<String> = values.iter().map(|v| papx_float(*v)).collect();
        calls.push(format!("mean([{}])", list.join(", ")));
        calls.push(format!("sample_deviation([{}])", list.join(", ")));
    }
    let printed = numbers_in(&run_with_main(
        "27-mean-and-deviation",
        "Option[Float]",
        &calls,
    ));
    assert_eq!(printed.len(), samples.len() * 2);
    let mut worst_mean = 0;
    for (pair, (values, deviation)) in printed.chunks(2).zip(&samples) {
        let within = (0..=MAX_MEAN_UNITS)
            .find(|units| mean_is_within(values, pair[0], *units))
            .unwrap_or_else(|| panic!("the mean of {values:?} is {:e}", pair[0]));
        worst_mean = worst_mean.max(within);
        if let Some(deviation) = deviation {
            assert!(
                units_apart(pair[1], *deviation) <= MAX_ROOT_UNITS,
                "the deviation of {values:?} is {:e}, not {deviation:e}",
                pair[1]
            );
        }
        if values.iter().all(|v| *v == values[0]) {
            assert_eq!((pair[0], pair[1]), (values[0], 0.0), "{values:?}");
        }
    }
    assert_eq!(worst_mean, MAX_MEAN_UNITS);
    let at = samples
        .iter()
        .position(|(values, _)| *values == POSITIVE_MEAN_WITNESS)
        .expect("the mean of 3, 7 and 2⁵⁵ is sampled");
    let witness = printed[2 * at];
    let exact: i128 = POSITIVE_MEAN_WITNESS
        .iter()
        .map(|v| *v as i128)
        .sum::<i128>()
        / POSITIVE_MEAN_WITNESS.len() as i128;
    assert_eq!(witness, exact as f64, "{POSITIVE_MEAN_WITNESS:?}");
    assert_eq!(exact as f64 as i128, exact);
    assert_eq!(exact, POSITIVE_MEAN_PRINTED);
    assert!(
        samples.len() >= SWEEP_MINIMUM_CASES,
        "{} samples",
        samples.len()
    );
}

#[test]
fn the_runner_stops_a_child_that_writes_too_much_and_refuses_bytes_that_are_not_utf8() {
    let shell = |script: String| {
        let mut command = Command::new("sh");
        command.args(["-c", &script]);
        command
    };
    let long = LIMIT.as_secs() * 2;
    let flood = format!("head -c {} /dev/zero", OUTPUT_CAP + 1);
    for script in [
        format!("{flood}; sleep {long} & exec sleep {long}"),
        format!("(sleep 0.3; {flood}; exec sleep {long} >/dev/null 2>&1) & exit 0"),
        format!("{flood}; sleep {long} >/dev/null 2>&1 &"),
        format!("{flood}; sleep {long} &"),
    ] {
        let started = Instant::now();
        let (group, outcome) = run_limited(shell(script.clone()), LIMIT);
        assert_eq!(
            outcome.map(|outcome| outcome.code),
            Err(format!("wrote more than {OUTPUT_CAP} bytes")),
            "{script}"
        );
        assert!(
            started.elapsed() < LIMIT,
            "{script}: {:?}",
            started.elapsed()
        );
        assert_eq!(group_alive(group), Ok(false), "{script}");
    }
    let (group, invalid) = run_limited(shell("printf '\\377'".to_owned()), LIMIT);
    assert_eq!(
        invalid.map(|outcome| outcome.code),
        Err("wrote stdout that is not UTF-8".to_owned())
    );
    assert_eq!(group_alive(group), Ok(false), "group {group}");
}

#[test]
fn the_runner_stops_a_child_that_runs_past_its_limit() {
    let limit = Duration::from_millis(SHORT_LIMIT_MILLIS);
    let long = LIMIT.as_secs() * 2;
    let mut command = Command::new("sh");
    command.args(["-c", &format!("sleep {long} & exec sleep {long}")]);
    let started = Instant::now();
    let (group, outcome) = run_limited(command, limit);
    let elapsed = started.elapsed();
    assert_eq!(
        outcome.map(|outcome| outcome.code),
        Err(format!("ran longer than {limit:?}"))
    );
    assert!(elapsed >= limit, "stopped after {elapsed:?}");
    assert!(elapsed < limit + KILL_GRACE, "stopped after {elapsed:?}");
    assert_eq!(group_alive(group), Ok(false), "group {group}");
}

#[test]
fn the_cleanup_times_out_naming_a_group_whose_killed_member_is_not_reaped() {
    let long = LIMIT.as_secs() * 2;
    let sleeper = |group: u32| {
        Command::new("sleep")
            .arg(long.to_string())
            .process_group(i32::try_from(group).expect("a process id"))
            .spawn()
            .expect("the sleeper starts")
    };
    let mut leader = sleeper(0);
    let group = leader.id();
    let mut member = sleeper(group);
    assert!(kill_group(group, "KILL"), "group {group}");
    let deadline = Instant::now() + Duration::from_millis(SHORT_LIMIT_MILLIS);
    let cleanup = clean_up_after_kill(&mut leader, group, &[], deadline);
    assert_eq!(
        cleanup.map(|status| status.code()),
        Err(format!(
            "cleanup of group {group} timed out: it was still present"
        ))
    );
    member.wait().expect("the member is reaped");
    assert_eq!(group_alive(group), Ok(false), "group {group}");
}

#[test]
fn every_recorded_output_has_its_program() {
    let programs = names_with(".papx");
    for output in names_with(".out") {
        assert!(
            programs.contains(&format!("{}.papx", stem(&output))),
            "{output} has no program"
        );
    }
}

#[test]
fn the_quadratic_roots_match_the_stable_formula_and_are_roots() {
    let output = recorded("26-quadratic-formula");
    let printed = numbers_in(&output);
    let solutions: Vec<(&str, Vec<f64>)> = QUADRATICS
        .iter()
        .map(|&(a, b, c)| reference_solution(a, b, c))
        .collect();
    let kinds: Vec<&str> = solutions.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(variants_in(&output, "Roots"), kinds);
    let root_count: usize = solutions.iter().map(|(_, roots)| roots.len()).sum();
    assert_eq!(printed.len(), root_count, "{printed:?}");
    let mut unread = printed.as_slice();
    for (quadratic, (_, roots)) in QUADRATICS.iter().zip(&solutions) {
        let (printed_roots, rest) = unread.split_at(roots.len());
        unread = rest;
        for (got, want) in printed_roots.iter().zip(roots) {
            assert!(
                units_apart(*got, *want) <= MAX_ROOT_UNITS,
                "{got} against {want}"
            );
        }
        if *quadratic == CANCELLING_DISCRIMINANT {
            assert_eq!(printed_roots, CANCELLING_DISCRIMINANT_ROOTS);
        }
        if *quadratic == CANCELLING_QUADRATIC {
            let (a, b, c) = *quadratic;
            for x in printed_roots {
                let residual = (a * x * x + b * x + c).abs();
                let scale = (a * x * x).abs() + (b * x).abs() + c.abs();
                assert!(
                    residual <= f64::from(RESIDUAL_EPSILONS) * f64::EPSILON * scale,
                    "{x} is not a root"
                );
            }
        }
    }
}

#[test]
fn the_statistics_match_rust_within_one_unit_and_pin_the_hand_errors() {
    let printed = numbers_in(&recorded("27-mean-and-deviation"));
    let [
        scores_mean,
        scores_deviation,
        midpoint_mean,
        textbook_deviation,
        smallest_int,
        identical_mean,
        identical_deviation,
        large_identical_mean,
        large_identical_deviation,
    ] = printed[..]
    else {
        panic!("27 prints nine numbers: {printed:?}");
    };
    assert_eq!(
        (large_identical_mean, large_identical_deviation),
        (LARGE_IDENTICAL_SAMPLE[0], 0.0),
        "the mean and deviation of identical values near the largest Float"
    );
    assert_eq!(scores_mean, exact_mean(&SCORES), "the mean of the scores");
    assert_eq!(scores_mean, 569.0 / 7.0, "{SCORES:?}");
    assert_eq!(
        identical_mean, IDENTICAL_SAMPLE[0],
        "the mean of identical values"
    );
    assert_eq!(
        identical_deviation, 0.0,
        "the deviation of identical values"
    );
    assert_eq!(
        units_apart(scores_deviation, deviation(&SCORES)),
        1,
        "the deviation of the scores"
    );
    assert_eq!(
        midpoint_mean,
        exact_mean(&MIDPOINT_SAMPLE),
        "the mean of two values"
    );
    assert!(
        units_apart(textbook_deviation, deviation(&TEXTBOOK_SAMPLE)) <= 1,
        "the deviation of eight values"
    );
    assert_eq!(
        units_apart(smallest_int, i64::MIN as f64),
        1,
        "the smallest Int"
    );
}

#[test]
fn far_and_near_distances_are_scaled_before_squaring() {
    let printed = numbers_in(&recorded("02-distance"));
    let scaled = &printed[printed.len() - FAR_AND_NEAR.len()..];
    let references: Vec<f64> = FAR_AND_NEAR.iter().map(|x| x.hypot(0.0)).collect();
    assert_eq!(scaled, references);
    assert_eq!(references, FAR_AND_NEAR);
}

#[test]
fn the_expression_evaluator_returns_overflow_as_an_error() {
    let source = std::fs::read_to_string(programs_dir().join("12-expression-parser.papx"))
        .expect("program 12");
    let called: Vec<&str> = source
        .split("evaluate(\"")
        .skip(1)
        .filter_map(|rest| rest.split_once("\")").map(|(text, _)| text))
        .collect();
    let printed = recorded("12-expression-parser");
    let results: Vec<&str> = printed
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(", ")
        .collect();
    assert_eq!(called.len(), results.len(), "{results:?}");
    for (expression, value) in EVALUATIONS {
        let at = called
            .iter()
            .position(|c| *c == expression)
            .unwrap_or_else(|| panic!("program 12 evaluates {expression}"));
        let expected = match value {
            Some(n) => format!("Ok({n})"),
            None => format!("Err(\"{OVERFLOW_REFUSAL}\")"),
        };
        assert_eq!(results[at], expected, "{expression}");
    }
}

#[test]
fn the_power_and_settings_messages_name_the_real_problem() {
    for (program, line) in [
        (
            "03-powers",
            "1 to the power -1 is not computed: power takes no negative exponent",
        ),
        (
            "18-error-handling",
            "settings-two-equals.txt: line 1: workers is not a whole number: 2=3",
        ),
    ] {
        assert!(
            recorded(program).lines().any(|l| l == line),
            "{program} must print {line}"
        );
    }
}

#[test]
fn the_interest_balances_match_an_independent_loop() {
    let printed = recorded("05-compound-interest");
    let reported: Vec<&str> = printed
        .lines()
        .filter(|l| l.starts_with("after "))
        .collect();
    let mut expected = Vec::new();
    let mut balance = PRINCIPAL_CENTS;
    for month in 1..=MONTHS {
        balance += month_interest(balance);
        if month % REPORT_EVERY_MONTHS == 0 {
            expected.push(format!(
                "after {} years: ${}.{:02}",
                month / MONTHS_PER_YEAR,
                balance / 100,
                balance % 100
            ));
        }
    }
    assert_eq!(reported, expected);
    let earned = balance - PRINCIPAL_CENTS;
    let earned_line = format!("interest earned: ${}.{:02}", earned / 100, earned % 100);
    assert!(
        printed.lines().any(|l| l == earned_line),
        "missing {earned_line}"
    );
}

#[test]
fn the_overdrafts_and_ties_round_half_to_even() {
    let printed = recorded("05-compound-interest");
    let overdrafts: Vec<String> = OVERDRAFTS_CENTS
        .iter()
        .map(|overdraft| {
            let interest = -month_interest(-overdraft);
            format!(
                "one month on an overdraft of ${}.{:02}: -${}.{:02}",
                overdraft / 100,
                overdraft % 100,
                interest / 100,
                interest % 100
            )
        })
        .collect();
    let printed_overdrafts: Vec<&str> = printed
        .lines()
        .filter(|l| l.starts_with("one month on an overdraft"))
        .collect();
    assert_eq!(printed_overdrafts, overdrafts);
    let ties: Vec<&str> = printed
        .lines()
        .filter(|l| l.contains("ties to even"))
        .collect();
    let rounded_divisions: Vec<(i128, i128)> = SMALL_TIES
        .into_iter()
        .chain([SMALLEST_INT_DIVISION])
        .chain(NEGATIVE_DENOMINATOR_DIVISIONS)
        .chain([LARGE_REMAINDER_DIVISION])
        .collect();
    let smallest = i128::from(i64::MIN);
    let smallest_money = format!(
        "the smallest Int as money: -${}.{:02}",
        -(smallest / 100),
        -(smallest % 100)
    );
    assert!(
        printed.lines().any(|l| l == smallest_money),
        "missing {smallest_money}"
    );
    assert_eq!(ties.len(), rounded_divisions.len(), "{ties:?}");
    for (line, (numerator, denominator)) in ties.iter().zip(rounded_divisions) {
        let expected = format!(
            "{numerator} / {denominator} to the nearest, ties to even: {}",
            half_even(numerator, denominator)
        );
        assert_eq!(*line, expected);
    }
}

#[test]
fn every_hand_error_size_the_programs_readme_states_is_measured() {
    let readme = fs::read_to_string(programs_dir().join("README.md")).expect("the programs README");
    let distance = numbers_in(&recorded("02-distance"));
    let root = distance.first().expect("the root of 2 is printed first");
    let statistics = numbers_in(&recorded("27-mean-and-deviation"));
    let [_, printed_deviation, _, _, printed_smallest, ..] = statistics[..] else {
        panic!("27 prints its mean, deviation and smallest Int: {statistics:?}");
    };
    let deviation_off = units_apart(printed_deviation, deviation(&SCORES));
    let smallest_off = units_apart(printed_smallest, i64::MIN as f64);
    assert_eq!(
        deviation_off, smallest_off,
        "the deviation and smallest Int errors of 27"
    );
    let root_off = units_apart(*root, 2.0_f64.sqrt());
    let measured: BTreeSet<String> = [root_off, deviation_off, MAX_DISTANCE_UNITS, MAX_MEAN_UNITS]
        .map(units_in_words)
        .into();
    for (place, stated) in [("the programs README", &readme)] {
        let sizes = stated_unit_sizes(stated);
        assert!(!sizes.is_empty(), "{place} states no error size");
        for size in sizes {
            assert!(
                measured.contains(&size),
                "{place} says {size}, but the test measures {measured:?}"
            );
        }
    }
    let units_in_the_last_place_off =
        |off: u64| format!("{} in the last place off", units_in_words(off));
    for (program, _, readme_phrase) in [
        (
            "02-distance",
            vec![units_in_the_last_place_off(root_off)],
            units_in_the_last_place_off(root_off),
        ),
        (
            "27-mean-and-deviation",
            vec![
                format!("`sqrt` ({})", units_in_the_last_place_off(deviation_off)),
                format!(
                    "{} for the smallest Int",
                    units_in_the_last_place_off(smallest_off)
                ),
            ],
            format!(
                "Its deviation, and its conversion of the smallest Int, are each {}",
                units_in_the_last_place_off(deviation_off)
            ),
        ),
    ] {
        let readme_row = readme
            .lines()
            .find(|l| l.starts_with(&format!("| `{program}.papx`")))
            .unwrap_or_else(|| panic!("no README row for {program}"));
        assert!(
            readme_row.contains(&readme_phrase),
            "the README row of {program} must say: {readme_phrase}"
        );
    }
}
