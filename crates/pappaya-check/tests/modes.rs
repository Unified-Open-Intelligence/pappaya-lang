use pappaya_check::check;
use pappaya_diag::{Diagnostic, Edit, Span};
use pappaya_syntax::parse;

const TAKE: &str = "function take(sink xs: List[Int]) -> Int { return len(xs); }";

fn diagnostics(src: &str) -> Vec<Diagnostic> {
    check(&parse(&format!("{src}\nfunction main() {{}}")).expect("test program parses"))
        .err()
        .unwrap_or_default()
}

fn codes(src: &str) -> Vec<&'static str> {
    diagnostics(src).iter().map(|d| d.code.id()).collect()
}

fn at(line: u32, col: u32, end_col: u32) -> Span {
    Span {
        line,
        col,
        end_line: line,
        end_col,
        origin: 0,
        node: 0,
        sentence: None,
    }
}

fn only_fix_edits(src: &str, code: &str) -> Vec<Edit> {
    let found = diagnostics(src);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code.id(), code);
    found[0].fix.as_ref().expect("a fix").edits.clone()
}

#[test]
fn assign_to_let_e0200() {
    let edits = only_fix_edits("function f() { let x = 1; x = 2; }", "E0200");
    assert_eq!(
        edits,
        [Edit {
            span: at(1, 16, 19),
            replacement: "var".into()
        }]
    );
}

#[test]
fn assign_to_param_e0200() {
    let found = diagnostics("function f(x: Int) { x = 2; }");
    assert_eq!(
        found.iter().map(|d| d.code.id()).collect::<Vec<_>>(),
        ["E0200"]
    );
    assert_eq!(found[0].fix, None);
}

#[test]
fn assign_to_field_of_let_e0200() {
    assert_eq!(
        codes("struct P { x: Int } function f() { let p = P { x: 1 }; p.x = 2; }"),
        ["E0200"]
    );
}

#[test]
fn loop_item_is_immutable_e0200() {
    assert_eq!(codes("function f() { for x in [1] { x = 2; } }"), ["E0200"]);
}

#[test]
fn mode_parameters_are_mutable() {
    assert_eq!(
        codes("function g(inout a: Int) { a = a + 1; }"),
        Vec::<&str>::new()
    );
    assert_eq!(
        codes("function g(sink a: List[Int]) { push(inout a, 1); }"),
        Vec::<&str>::new()
    );
}

#[test]
fn push_without_inout_e0202() {
    let edits = only_fix_edits(
        "function f() { var xs: List[Int] = []; push(xs, 1); }",
        "E0202",
    );
    assert_eq!(
        edits,
        [Edit {
            span: at(1, 45, 45),
            replacement: "inout ".into()
        }]
    );
}

#[test]
fn sink_without_marker_e0202() {
    let edits = only_fix_edits(
        &format!("{TAKE} function f() {{ var x = [1]; take(x); }}"),
        "E0202",
    );
    assert_eq!(edits[0].replacement, "sink ");
}

#[test]
fn inout_marker_on_let_param_e0207() {
    assert_eq!(
        codes("function g(a: Int) {} function f() { var x = 1; g(inout x); }"),
        ["E0207"]
    );
    assert_eq!(
        codes(&format!(
            "{TAKE} function f() {{ var x = [1]; push(sink x, 1); }}"
        )),
        ["E0207"]
    );
}

#[test]
fn inout_on_literal_e0206() {
    assert_eq!(codes("function f() { push(inout [1], 2); }"), ["E0206"]);
}

#[test]
fn inout_on_let_local_e0206() {
    assert_eq!(
        codes("function f() { let xs = [1]; push(inout xs, 2); }"),
        ["E0206"]
    );
    assert_eq!(
        codes("function f(xs: List[Int]) { push(inout xs, 2); }"),
        ["E0206"]
    );
}

#[test]
fn same_var_twice_e0201() {
    let swap = "function swap(inout a: Int, inout b: Int) {}";
    assert_eq!(
        codes(&format!(
            "{swap} function f() {{ var a = 1; swap(inout a, inout a); }}"
        )),
        ["E0201"]
    );
}

#[test]
fn inout_and_read_same_call_e0201() {
    let g = "function g(inout a: Int, b: Int) {}";
    assert_eq!(
        codes(&format!("{g} function f() {{ var a = 1; g(inout a, a); }}")),
        ["E0201"]
    );
    let h = "function h(a: Int, inout b: Int) {}";
    assert_eq!(
        codes(&format!(
            "{h} function f() {{ var a = 1; h(a + 1, inout a); }}"
        )),
        ["E0201"]
    );
}

#[test]
fn assign_and_inout_same_statement_e0201() {
    let g = "function g(inout a: Int) -> Int { return 1; }";
    assert_eq!(
        codes(&format!(
            "{g} function f() {{ var a = 1; a = g(inout a); }}"
        )),
        ["E0201"]
    );
}

#[test]
fn use_after_sink_e0203() {
    assert_eq!(
        codes(&format!(
            "{TAKE} function f() -> Int {{ var x = [1]; take(sink x); return len(x); }}"
        )),
        ["E0203"]
    );
    assert_eq!(
        codes(&format!(
            "{TAKE} function f() -> Int {{ var x = [1]; return take(sink x) + len(x); }}"
        )),
        ["E0203"]
    );
}

#[test]
fn reassign_after_sink_ok() {
    let src = format!(
        "{TAKE} function f() -> Int {{ var x = [1]; take(sink x); x = [1]; return len(x); }}"
    );
    assert_eq!(codes(&src), Vec::<&str>::new());
}

#[test]
fn sink_in_one_branch_counts_after_the_if() {
    let src = format!(
        "{TAKE} function f() -> Int {{ var x = [1]; if true {{ take(sink x); }} return len(x); }}"
    );
    assert_eq!(codes(&src), ["E0203"]);
    let src = format!(
        "{TAKE} function f() -> Int {{ var x = [1]; if true {{ take(sink x); }} else {{ x = [2]; }} return len(x); }}"
    );
    assert_eq!(codes(&src), ["E0203"]);
}

#[test]
fn sink_inside_loop_e0203() {
    let src = format!(
        "{TAKE} function f() {{ var x = [1]; var i = 0; while i < 2 {{ take(sink x); i = i + 1; }} }}"
    );
    assert_eq!(codes(&src), ["E0203"]);
}

#[test]
fn sink_inside_loop_reassigned_ok() {
    let src = format!(
        "{TAKE} function f() {{ var x = [1]; var i = 0; while i < 2 {{ take(sink x); x = [2]; i = i + 1; }} }}"
    );
    assert_eq!(codes(&src), Vec::<&str>::new());
}

#[test]
fn sink_of_a_loop_local_ok() {
    let src = format!("{TAKE} function f() {{ for i in [1, 2] {{ var x = [i]; take(sink x); }} }}");
    assert_eq!(codes(&src), Vec::<&str>::new());
}

fn with_take(body: &str) -> Vec<&'static str> {
    codes(&format!("{TAKE}\nfunction f(c: Bool) -> Int {{ {body} }}"))
}

#[test]
fn a_sink_in_a_while_condition_repeats_each_time_round() {
    assert_eq!(
        with_take("var x = [1]; while take(sink x) > 0 { } return 0;"),
        ["E0203"]
    );
    assert_eq!(
        with_take("var x = [1]; while take(sink x) > 0 { x = [2]; } return 0;"),
        Vec::<&str>::new()
    );
    assert_eq!(
        with_take("var x = [1]; while take(sink x) > 0 { x = [2]; } return len(x);"),
        ["E0203"]
    );
}

#[test]
fn a_branch_that_returns_does_not_give_its_sink_to_the_code_after() {
    assert_eq!(
        with_take("var x = [1]; if c { take(sink x); return 0; } return len(x);"),
        Vec::<&str>::new()
    );
    assert_eq!(
        with_take("var x = [1]; take(sink x); if c { x = [1]; } else { x = [2]; } return len(x);"),
        Vec::<&str>::new()
    );
    assert_eq!(
        with_take("var x = [1]; take(sink x); if c { x = [1]; } return len(x);"),
        ["E0203"]
    );
}

#[test]
fn an_else_if_condition_sinks_only_for_the_arms_after_it() {
    assert_eq!(
        with_take(
            "var x = [1]; if c { return len(x); } else if take(sink x) > 0 { return 1; } return 2;"
        ),
        Vec::<&str>::new()
    );
    assert_eq!(
        with_take(
            "var x = [1]; if take(sink x) > 0 { return 1; } else if c { return len(x); } return 2;"
        ),
        ["E0203"]
    );
}

#[test]
fn a_loop_body_that_returns_may_sink() {
    assert_eq!(
        with_take("var x = [1]; while true { let n = take(sink x); return n; } return 0;"),
        Vec::<&str>::new()
    );
    assert_eq!(
        with_take("var x = [1]; for i in [1] { if c { return take(sink x); } } return len(x);"),
        Vec::<&str>::new()
    );
}

#[test]
fn sinks_follow_left_to_right_order_in_a_comparison() {
    assert_eq!(
        codes(&format!(
            "{TAKE}\nfunction wrap(x: List[Int]) -> Result[Int, String] {{ return Ok(1); }}\nfunction f() -> Bool {{ var x = [1]; return Ok(take(sink x)) == wrap(x); }}"
        )),
        ["E0203"]
    );
}

#[test]
fn the_parameter_mode_decides_what_an_argument_does() {
    assert_eq!(
        codes(
            "function read(x: Int) -> Int { return x; }\nfunction f() -> Int { var x = 1; read(sink x); return x; }"
        ),
        ["E0207"]
    );
    assert_eq!(
        with_take("var x = [1]; take(x); return len(x);"),
        ["E0202", "E0203"]
    );
    assert_eq!(
        codes(
            "function both(inout a: Int, inout b: Int) {}\nfunction f() { var a = 1; both(a, a); }"
        ),
        ["E0202", "E0202", "E0201"]
    );
}

#[test]
fn e0202_offers_a_fix_only_for_a_mutable_place() {
    let found = diagnostics("function bump(inout n: Int) {}\nfunction f() { bump(1); }");
    let summary: Vec<(&str, bool)> = found
        .iter()
        .map(|d| (d.code.id(), d.fix.is_some()))
        .collect();
    assert_eq!(summary, [("E0202", false), ("E0206", false)]);
}

#[test]
fn an_inout_variable_cannot_appear_in_its_own_place_or_target_indexes() {
    let grow = "function grow(inout xs: List[Int]) -> Int { push(inout xs, 1); return 0; }\nfunction bump(inout n: Int) {}";
    for body in [
        "var xs = [0]; bump(inout xs[xs[0]]);",
        "var xs = [0]; bump(inout xs[grow(inout xs)]);",
        "var xs = [0]; xs[grow(inout xs)] = 4;",
    ] {
        assert_eq!(
            codes(&format!("{grow}\nfunction f() {{ {body} }}")),
            ["E0201"],
            "{body}"
        );
    }
}
