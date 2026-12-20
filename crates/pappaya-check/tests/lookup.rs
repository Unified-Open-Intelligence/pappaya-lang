use pappaya_check::check;
use pappaya_check::resolved::Program;
use pappaya_diag::Diagnostic;
use pappaya_syntax::parse;

const TAKE: &str = "function take(sink xs: List[Int]) -> Int { return len(xs); }";

fn checked(src: &str) -> Result<Program, Vec<Diagnostic>> {
    check(&parse(&format!("{src}\nfunction main() {{}}")).expect("test program parses"))
}

fn accepted(src: &str) {
    let result = checked(src);
    assert!(result.is_ok(), "{:?}", result.err());
}

fn found(src: &str) -> Vec<(&'static str, u32, u32)> {
    checked(src)
        .err()
        .unwrap_or_default()
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.code.id(),
                diagnostic.span.line,
                diagnostic.span.col,
            )
        })
        .collect()
}

#[test]
fn a_name_declared_twice_in_one_scope_is_e0113_and_reads_the_first() {
    let int_first = "function f() -> Int {
    let x = 1;
    let x = \"two\";
    return x;
}";
    assert_eq!(found(int_first), [("E0113", 3, 9)]);
    let string_first = "function f() -> Int {
    let x = \"one\";
    let x = 2;
    return x;
}";
    assert_eq!(found(string_first), [("E0113", 3, 9), ("E0100", 4, 12)]);
}

#[test]
fn a_name_shadowed_in_an_inner_block_is_e0113_and_reads_the_outer_local_inside_and_after() {
    let shadowed = "function f() -> Int {
    let x = 1;
    if true {
        let x = \"inner\";
        let s: String = x;
    }
    return x;
}";
    assert_eq!(found(shadowed), [("E0113", 4, 13), ("E0100", 5, 25)]);
}

#[test]
fn a_name_is_free_again_once_its_block_ends() {
    let reused = "function f(flag: Bool) -> Int {
    if flag {
        let x = \"inner\";
    } else {
        let x = true;
    }
    for x in [\"item\"] {}
    match Some(\"value\") {
        Some(x) => {}
        None => {}
    }
    let x = 1;
    return x;
}";
    accepted(reused);
}

#[test]
fn a_local_used_after_its_block_ends_is_e0101() {
    let after_if = "function f() -> Int {
    if true {
        let y = 1;
    }
    return y;
}";
    assert_eq!(found(after_if), [("E0101", 5, 12)]);
    let after_loop = "function f() -> Int {
    for item in [1] {}
    return item;
}";
    assert_eq!(found(after_loop), [("E0101", 3, 12)]);
    let after_match = "function f() -> Int {
    match Some(1) {
        Some(n) => {}
        None => {}
    }
    return n;
}";
    assert_eq!(found(after_match), [("E0101", 6, 12)]);
}

#[test]
fn a_place_given_away_with_sink_stays_given_away_until_assigned_e0203() {
    let given_away = format!(
        "{TAKE}
function f() -> Int {{
    var xs = [1];
    let other = 2;
    if true {{
        let n = take(sink xs);
    }}
    return len(xs) + other;
}}"
    );
    assert_eq!(found(&given_away), [("E0203", 8, 16)]);
    let assigned_again = format!(
        "{TAKE}
function f() -> Int {{
    var xs = [1];
    let other = 2;
    if true {{
        let n = take(sink xs);
    }}
    xs = [2];
    return len(xs) + other;
}}"
    );
    accepted(&assigned_again);
}
