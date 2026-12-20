use pappaya_check::check;
use pappaya_syntax::parse;

const REPLY: &str = "enum Reply { Spoken(String), Silent }";
const FETCH: &str = "enum FetchProblem { Offline, NotNumber }";

const SURFACE: &str = r#"
struct Item { name: String, count: Int }
enum Reply { Spoken(String), Silent }
enum FetchProblem { Offline, NotNumber }

let LIMIT = 3;

function add_item(inout items: List[Item], name: String, count: Int) {
    push(inout items, Item { name: name, count: count });
}

function total(items: List[Item]) -> Int {
    var running = 0;
    for item in items {
        running = running + item.count;
    }
    return running;
}

function describe(reply: Reply) -> String {
    match reply {
        Reply.Spoken(text) => { return "said: " + text; }
        Reply.Silent => { return "nothing"; }
    }
}

function remote_count(body: String) -> Result[Int, FetchProblem] {
    match parse_int(trim(body)) {
        Some(n) => { return Ok(n); }
        None => { return Err(FetchProblem.NotNumber); }
    }
}

function doubled_count(body: String) -> Result[Int, FetchProblem] {
    let n = remote_count(body)?;
    return Ok(n * 2);
}

function countdown(start: Int) -> List[String] {
    var out: List[String] = [];
    var i = min(start, LIMIT);
    while i > 0 {
        if i % 2 == 0 {
            push(inout out, "even " + to_string(i));
        } else if i == 1 {
            push(inout out, "one");
        } else {
            push(inout out, to_string(i));
        }
        i = i - 1;
    }
    return out;
}

function first_two(items: List[Item]) -> Int {
    if len(items) < 2 and not (len(items) == 0) {
        return items[0].count;
    }
    var copy = items;
    copy[0].count = 0;
    return take_all(sink copy);
}

function take_all(sink items: List[Item]) -> Int {
    return len(items);
}

function main() -> Int {
    var items: List[Item] = [];
    add_item(inout items, "tea", 2);
    return total(items);
}
"#;

fn codes(src: &str) -> Vec<&'static str> {
    let program = parse(&format!("{src}\nfunction main() {{}}")).expect("test program parses");
    check(&program)
        .err()
        .unwrap_or_default()
        .iter()
        .map(|d| d.code.id())
        .collect()
}

fn none() -> Vec<&'static str> {
    Vec::new()
}

#[test]
fn surface_example_is_valid() {
    let found: Vec<_> = check(&parse(SURFACE).unwrap())
        .err()
        .unwrap_or_default()
        .into_iter()
        .map(|d| (d.code.id(), d.message))
        .collect();
    assert_eq!(found, []);
}

#[test]
fn missing_option_e0105() {
    let src = format!("{REPLY} function f(r: Reply) {{ match r {{ Reply.Silent => {{ }} }} }}");
    assert_eq!(codes(&src), ["E0105"]);
}

#[test]
fn bool_match_needs_both_e0105() {
    assert_eq!(
        codes("function f(b: Bool) { match b { true => { } } }"),
        ["E0105"]
    );
    assert_eq!(
        codes("function f(b: Bool) { match b { true => { } false => { } } }"),
        none()
    );
}

#[test]
fn wildcard_covers_ok() {
    assert_eq!(
        codes("function f(n: Int) { match n { 1 => { } _ => { } } }"),
        none()
    );
    let src = format!(
        "{REPLY} function f(r: Reply) {{ match r {{ Reply.Silent => {{ }} _ => {{ }} }} }}"
    );
    assert_eq!(codes(&src), none());
}

#[test]
fn option_and_result_cover_both_options() {
    assert_eq!(
        codes("function f(o: Option[Int]) { match o { Some(x) => { } None => { } } }"),
        none()
    );
    assert_eq!(
        codes("function f(o: Option[Int]) { match o { Some(x) => { } } }"),
        ["E0105"]
    );
    assert_eq!(
        codes("function f(r: Result[Int, String]) { match r { Ok(x) => { } Err(e) => { } } }"),
        none()
    );
    assert_eq!(
        codes("function f(r: Result[Int, String]) { match r { Err(_) => { } } }"),
        ["E0105"]
    );
}

#[test]
fn int_match_needs_wildcard_e0105() {
    assert_eq!(
        codes("function f(n: Int) { match n { 1 => { } 2 => { } } }"),
        ["E0105"]
    );
    assert_eq!(
        codes("function f(s: String) { match s { \"a\" => { } } }"),
        ["E0105"]
    );
}

#[test]
fn unknown_variant_e0108() {
    let src =
        format!("{REPLY} function f(r: Reply) {{ match r {{ Reply.Loud => {{ }} _ => {{ }} }} }}");
    assert_eq!(codes(&src), ["E0108"]);
}

#[test]
fn variant_arity_e0109() {
    let src = format!(
        "{REPLY} function f(r: Reply) {{ match r {{ Reply.Spoken(a, b) => {{ }} _ => {{ }} }} }}"
    );
    assert_eq!(codes(&src), ["E0109"]);
    let src = format!(
        "{REPLY} function f(r: Reply) {{ match r {{ Reply.Silent(a) => {{ }} _ => {{ }} }} }}"
    );
    assert_eq!(codes(&src), ["E0109"]);
}

#[test]
fn pattern_kind_e0118() {
    assert_eq!(
        codes("function f(n: Int) { match n { Some(x) => { } _ => { } } }"),
        ["E0118"]
    );
    assert_eq!(
        codes("function f(n: Int) { match n { \"a\" => { } _ => { } } }"),
        ["E0118"]
    );
    let src = format!(
        "{REPLY} {FETCH} function f(r: Reply) {{ match r {{ FetchProblem.Offline => {{ }} _ => {{ }} }} }}"
    );
    assert_eq!(codes(&src), ["E0118"]);
}

#[test]
fn case_values_have_the_option_types() {
    let src =
        "function f(o: Option[Int]) { match o { Some(x) => { let y: String = x; } None => { } } }";
    assert_eq!(codes(src), ["E0100"]);
    let src = format!(
        "{REPLY} function f(r: Reply) -> String {{ match r {{ Reply.Spoken(t) => {{ return t; }} _ => {{ }} }} return \"\"; }}"
    );
    assert_eq!(codes(&src), none());
}

#[test]
fn nested_pattern_is_p0001() {
    let error = parse(
        "function f(o: Option[Result[Int, Int]]) { match o { Some(Ok(x)) => { } _ => { } } }",
    )
    .unwrap_err();
    assert_eq!(error.code.id(), "P0001");
}

#[test]
fn missing_return_e0119() {
    assert_eq!(
        codes("function f(b: Bool) -> Int { if b { return 1; } }"),
        ["E0119"]
    );
    assert_eq!(codes("function f() -> Int { }"), ["E0119"]);
}

#[test]
fn if_else_returning_on_every_branch_ok() {
    let src = "function f(b: Bool) -> Int { if b { return 1; } else if not b { return 2; } else { return 3; } }";
    assert_eq!(codes(src), none());
}

#[test]
fn return_in_every_match_arm_ok() {
    let src = format!(
        "{REPLY} function describe(reply: Reply) -> String {{ match reply {{ Reply.Spoken(text) => {{ return \"said: \" + text; }} Reply.Silent => {{ return \"nothing\"; }} }} }}"
    );
    assert_eq!(codes(&src), none());
}

#[test]
fn while_does_not_count_as_return_e0119() {
    assert_eq!(
        codes("function f() -> Int { while true { return 1; } }"),
        ["E0119"]
    );
    assert_eq!(
        codes("function f() -> Int { for x in [1] { return x; } }"),
        ["E0119"]
    );
}

#[test]
fn try_in_non_result_fn_e0204() {
    let g = "function g() -> Result[Int, String] { return Ok(1); }";
    assert_eq!(
        codes(&format!(
            "{g} function f() -> Int {{ let n = g()?; return n; }}"
        )),
        ["E0204"]
    );
}

#[test]
fn try_ok() {
    let src = format!(
        "{FETCH} function remote_count(body: String) -> Result[Int, FetchProblem] {{ return Err(FetchProblem.Offline); }}
         function doubled_count(body: String) -> Result[Int, FetchProblem] {{ let n = remote_count(body)?; return Ok(n * 2); }}"
    );
    assert_eq!(codes(&src), none());
}

#[test]
fn a_wrong_kind_of_pattern_is_reported_at_its_constructor() {
    let src = "function main() {\n    let n = 1;\n    match n {\n        Some(x) => {}\n        _ => {}\n    }\n}";
    let diagnostics = check(&parse(src).expect("parses")).expect_err("rejected");
    let found: Vec<_> = diagnostics
        .iter()
        .map(|d| {
            (
                d.code.id(),
                d.span.line,
                d.span.col,
                d.span.end_line,
                d.span.end_col,
            )
        })
        .collect();
    assert_eq!(found, [("E0118", 4, 9, 4, 13)]);
}

#[test]
fn a_repeated_option_needs_no_case_it_cannot_name() {
    let src = "enum C { A, A }\nfunction main() { match C.A { C.A => {} } }";
    let diagnostics = check(&parse(src).expect("parses")).expect_err("rejected");
    let codes: Vec<&str> = diagnostics.iter().map(|d| d.code.id()).collect();
    assert_eq!(codes, ["E0113"]);
}
