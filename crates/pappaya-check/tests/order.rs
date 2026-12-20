use pappaya_check::check;
use pappaya_syntax::ast::{Item, StmtKind};
use pappaya_syntax::parse;

fn found(returns: &str, body: &str) -> Vec<(&'static str, u32)> {
    let source = format!(
        "function take(sink n: Int) -> Int {{ return n; }}\nfunction main() -> {returns} {{\n{body}\n}}"
    );
    let program = parse(&source).unwrap_or_else(|_| panic!("parses:\n{source}"));
    match check(&program) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.code.id(), diagnostic.span.col))
            .collect(),
    }
}

fn codes(returns: &str, body: &str) -> Vec<&'static str> {
    let mut codes: Vec<&'static str> = found(returns, body)
        .into_iter()
        .map(|(code, _)| code)
        .collect();
    codes.sort_unstable();
    codes
}

const NOTHING: [&str; 0] = [];

#[test]
fn a_peer_never_lends_its_type_and_every_listed_case_checks() {
    let in_result_int = [
        "let r = [-Err(\"e\")?, 1]; return Ok(0);",
        "let r = [1, -Err(\"e\")?]; return Ok(0);",
        "let r = [Ok(1), Ok(-Err(\"e\")?), Err(\"s\")]; return Ok(0);",
        "let r = [Err(\"s\"), Ok(-Err(\"e\")?), Ok(1)]; return Ok(0);",
        "let n: Int = [42][Err(\"stop\")?]; return Ok(n);",
        "let n: Int = (Err(\"e\")?)[0]; return Ok(n);",
        "let b: Bool = (Err(\"e\")?)[0] == 1; return Ok(0);",
        "let b: Bool = 1 == (Err(\"e\")?)[0]; return Ok(0);",
        "let n: Int = Err(\"e\")? + Err(\"e\")?; return Ok(n);",
    ];
    for body in in_result_int {
        assert_eq!(codes("Result[Int, String]", body), NOTHING, "{body}");
    }
    let in_result_bool = [
        "return Ok(-Err(\"e\")? == (1 + 0));",
        "return Ok((1 + 0) == -Err(\"e\")?);",
        "return Ok(true or (-Err(\"e\")? == (1 + 0)));",
        "return Ok(true or ((1 + 0) == -Err(\"e\")?));",
    ];
    for body in in_result_bool {
        assert_eq!(codes("Result[Bool, String]", body), NOTHING, "{body}");
    }
    assert_eq!(
        codes(
            "Result[Bool, String]",
            "return Ok(Err(\"e\")? == Err(\"e\")?);"
        ),
        ["E0112"]
    );
    assert_eq!(
        codes("Int", "let n: Int = -Err(\"e\")?; return 0;"),
        ["E0204"]
    );
}

#[test]
fn a_failed_operand_makes_the_whole_value_unknown_and_adds_no_error() {
    for (returns, body) in [
        ("String", "let s: String = nope + 1; return s;"),
        ("Int", "let n: Int = nope == 1; return n;"),
        ("Int", "return not nope;"),
        ("Unit", "let x = nope + 1; let s: String = x;"),
        ("Unit", "let r = Ok(not nope);"),
        ("Unit", "let r = [Ok(not nope)];"),
        ("Unit", "let r = Ok(nope);"),
        ("Unit", "let r = [Ok(nope)];"),
        (
            "Result[Int, String]",
            "let r = nope + Err(\"e\")?; return Ok(0);",
        ),
        (
            "Result[Int, String]",
            "let r = Err(\"e\")? + nope; return Ok(0);",
        ),
        (
            "Result[Int, String]",
            "let r = nope < Err(\"e\")?; return Ok(0);",
        ),
        (
            "Result[Int, String]",
            "let r = Err(\"e\")? < nope; return Ok(0);",
        ),
    ] {
        assert_eq!(codes(returns, body), ["E0101"], "{body}");
    }
}

#[test]
fn the_items_that_did_not_fail_are_still_compared() {
    for items in ["[nope, 1, \"x\"]", "[1, nope, \"x\"]", "[1, \"x\", nope]"] {
        let body = format!("let r = {items};");
        assert_eq!(codes("Unit", &body), ["E0100", "E0101"], "{items}");
    }
    for comparison in [
        "Ok(1) == Ok(\"x\")",
        "Ok(\"x\") == Ok(1)",
        "Ok(1) != Ok(\"x\")",
        "Ok(\"x\") != Ok(1)",
    ] {
        let body = format!("return {comparison};");
        assert_eq!(codes("Bool", &body), ["E0100"], "{comparison}");
    }
    assert_eq!(codes("Bool", "return Ok(1) == Ok(1);"), ["E0112"]);
    assert_eq!(codes("Unit", "let n = nope + true;"), ["E0100", "E0101"]);
    assert_eq!(
        codes("Unit", "let bad = nope; let r = None;"),
        ["E0101", "E0112"]
    );
}

#[test]
fn a_list_whose_items_disagree_has_one_mismatch_in_every_order() {
    let items = ["Some(1)", "Some(\"x\")", "true"];
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for order in orders {
        let list = order.map(|at| items[at]).join(", ");
        let body = format!("let r = [{list}];");
        assert_eq!(found("Unit", &body), [("E0100", 9)], "{list}");
    }
}

#[test]
fn a_name_given_away_on_the_left_cannot_be_read_on_the_right() {
    let given_then_read = "    var x = 1;\n    let v = take(sink x) + x;\n    return 0;";
    assert_eq!(found("Int", given_then_read), [("E0203", 28)]);
    let read_then_given = "    var x = 1;\n    let v = x + take(sink x);\n    return v;";
    assert_eq!(found("Int", read_then_given), []);
}

fn checks(returns: &str, body: &str) -> bool {
    let source = format!(
        "function take(sink n: Int) -> Int {{ return n; }}\nfunction main() -> {returns} {{\n{body}\n}}"
    );
    let program = parse(&source).unwrap_or_else(|_| panic!("parses:\n{source}"));
    check(&program).is_ok()
}

#[test]
fn a_question_mark_outside_a_result_function_is_refused_whatever_its_operand() {
    assert_eq!(found("String", "return [Ok(1)][0]?;"), [("E0204", 8)]);
    for (returns, body) in [
        ("Int", "let n: Int = [Ok(1)][0]?; return n;"),
        ("Int", "let n: Int = [[Ok(1)]][0][0]?; return n;"),
        ("Bool", "return [Err(\"e\")][0]? == 1;"),
        ("Unit", "let r = [Ok(1), Ok(2)][1]?;"),
    ] {
        assert_eq!(codes(returns, body), ["E0204"], "{body}");
    }
    for body in [
        "let r = [([Ok(1)][0]? == 0), nope];",
        "let r = [nope, ([Ok(1)][0]? == 0)];",
        "let r = nope?;",
        "let r = [nope][0]?;",
    ] {
        assert_eq!(codes("Unit", body), ["E0101", "E0204"], "{body}");
    }
    assert!(checks("Result[Int, String]", "return Ok([Ok(1)][0]?);"));
}

#[test]
fn get_takes_its_type_from_the_other_side_of_a_comparison() {
    for comparison in ["get([-[][0]], 0) == w", "w == get([-[][0]], 0)"] {
        let body = format!("let w: Option[Int] = Some(1); return true or ({comparison});");
        assert!(checks("Bool", &body), "{comparison}");
    }
    assert!(checks(
        "Bool",
        "let w: Option[Int] = Some(1); return get([1 + -[][0]], 0) != w;"
    ));
}

#[test]
fn a_failed_index_position_makes_the_index_unknown() {
    for (returns, body) in [
        ("String", "return [1][nope];"),
        ("String", "let s: String = [42][nope]; return s;"),
        ("Unit", "let x = [][nope];"),
        ("Unit", "let x = [42][nope]; let s: String = x;"),
        ("Unit", "for x in [42][nope] {}"),
    ] {
        assert_eq!(codes(returns, body), ["E0101"], "{body}");
    }
    assert_eq!(codes("Unit", "let x = [42][\"x\"];"), ["E0116"]);
    assert_eq!(codes("Unit", "let x = 5[nope];"), ["E0101", "E0116"]);
}

#[test]
fn a_rejected_operator_gives_its_parent_no_type() {
    for body in [
        "let x = 1 == true;",
        "let x = Ok(1 == true);",
        "let x = [Ok(1 == true)];",
        "let x = Ok(not 1);",
        "let x = Ok(true and 1);",
        "let x = Some(1 + true);",
        "let x = Ok(-true);",
    ] {
        assert_eq!(codes("Unit", body), ["E0100"], "{body}");
    }
    for body in [
        "let x = Ok(None == None);",
        "let x = [Ok(None == None)];",
        "let x = Ok([] == []);",
    ] {
        assert_eq!(codes("Unit", body), ["E0112"], "{body}");
    }
}

#[test]
fn a_failed_item_leaves_the_others_checked_against_one_another() {
    let items = ["true", "-[][0]", "nope"];
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for order in orders {
        let list = order.map(|at| items[at]).join(", ");
        let body = format!("let r = [{list}];");
        assert_eq!(codes("Unit", &body), ["E0100", "E0101"], "{list}");
    }
    for body in [
        "let r = [nope, Some(true), Some(-[][0])];",
        "let r = [Some(-[][0]), nope, Some(true)];",
        "let r = nope == [true, -[][0]];",
        "let r = [true, -[][0]] == nope;",
    ] {
        assert_eq!(codes("Unit", body), ["E0100", "E0101"], "{body}");
    }
    for body in [
        "let r = nope + [true, -[][0]][0];",
        "let r = [true, -[][0]][0] + nope;",
    ] {
        assert_eq!(codes("Unit", body), ["E0100", "E0101"], "{body}");
    }
    assert_eq!(codes("Unit", "let r = 1 + [true, -[][0]];"), ["E0100"]);
    assert_eq!(codes("Unit", "let r = [nope, -[][0]];"), ["E0101"]);
}

#[test]
fn ordering_needs_numbers_or_strings_whatever_is_still_open() {
    assert_eq!(found("Bool", "return [] < [];"), [("E0100", 8)]);
    for comparison in ["None > None", "Ok(1) <= Ok(1)", "[] >= [1]", "nope < []"] {
        let body = format!("return {comparison};");
        let mut wanted = vec!["E0100"];
        if comparison.contains("nope") {
            wanted.push("E0101");
        }
        assert_eq!(codes("Bool", &body), wanted, "{comparison}");
    }
    assert_eq!(found("Bool", "return [] == [];"), [("E0112", 8)]);
    assert_eq!(
        codes(
            "Result[Bool, String]",
            "return Ok(Err(\"e\")? < Err(\"e\")?);"
        ),
        ["E0112"]
    );
    for comparison in ["Err(\"e\")? < 1", "1 > Err(\"e\")?", "[][0] < \"s\""] {
        let body = format!("return Ok({comparison});");
        assert!(checks("Result[Bool, String]", &body), "{comparison}");
    }
}

#[test]
fn an_operator_that_cannot_infer_its_operands_says_so_once() {
    assert_eq!(found("Unit", "let x = -(-[][0]);"), [("E0112", 10)]);
    assert_eq!(found("Unit", "let x = -(-(-[][0]));"), [("E0112", 10)]);
    assert_eq!(
        found(
            "Result[Int, String]",
            "let x = -(Err(\"a\")?) + -(Err(\"b\")?); return Ok(0);"
        ),
        [("E0112", 9)]
    );
    assert_eq!(
        codes("Unit", "let x = Err(\"a\")? + Err(\"b\")?;"),
        ["E0204", "E0204"]
    );
}

#[test]
fn a_call_that_breaks_exclusive_access_gives_the_same_codes_bare_and_wrapped() {
    let declarations = "function g(inout a: Int, b: Int) -> Int { return b; }";
    for wrapped in ["{e}", "Ok({e})", "Some({e})", "[{e}]", "[1, {e}]"] {
        let value = wrapped.replace("{e}", "g(inout n, n)");
        let body = format!("    var n = 1;\n    let v = {value};\n    return Ok(0);");
        let codes: Vec<&str> = found_in(declarations, " -> Result[Int, String]", &body)
            .into_iter()
            .map(|(code, _)| code)
            .collect();
        assert_eq!(codes, ["E0201"], "{value}");
    }
}

#[test]
fn a_call_refused_for_a_missing_marker_or_a_place_gives_its_comparison_no_type() {
    let declarations = "function g(inout a: Int, b: Int) -> Int { return b; }";
    for (value, code) in [
        ("g(n, 1) == true", "E0202"),
        ("g(inout 1, 1) == true", "E0206"),
    ] {
        let body = format!("    var n = 1;\n    let b = {value};");
        let codes: Vec<&str> = found_in(declarations, "", &body)
            .into_iter()
            .map(|(code, _)| code)
            .collect();
        assert_eq!(codes, [code], "{value}");
    }
}

#[test]
fn a_call_given_a_variable_after_sink_gives_the_same_codes_bare_and_wrapped() {
    let declarations =
        "function take(sink n: Int) -> Int { return n; }\nfunction f(n: Int) -> Int { return n; }";
    for call in ["abs(x)", "f(x)"] {
        for wrapped in [
            "{e}",
            "Ok({e})",
            "Some({e})",
            "[{e}]",
            "[{e}, 1]",
            "[1, {e}]",
        ] {
            let value = wrapped.replace("{e}", call);
            let body = format!(
                "    var x = 1;\n    let y = take(sink x);\n    let v = {value};\n    return Ok(0);"
            );
            let codes: Vec<&str> = found_in(declarations, " -> Result[Int, String]", &body)
                .into_iter()
                .map(|(code, _)| code)
                .collect();
            assert_eq!(codes, ["E0203"], "{value}");
        }
    }
    let body = "    var x = 1;\n    let y = take(sink x);\n    let z = x;\n    let s: String = z;";
    let copied: Vec<&str> = found_in(declarations, "", body)
        .into_iter()
        .map(|(code, _)| code)
        .collect();
    assert_eq!(copied, ["E0203"]);
}

#[test]
fn a_list_given_to_push_with_a_wrong_marker_rejects_the_call_and_its_item() {
    for wrapped in ["{e}", "Ok({e})", "Some({e})", "[{e}]", "[{e}, ()]"] {
        let value = wrapped.replace("{e}", "push(sink l, None == None)");
        let body = format!("    var l = [1];\n    let v = {value};\n    return Ok(0);");
        let codes: Vec<&str> = found_in("", " -> Result[Int, String]", &body)
            .into_iter()
            .map(|(code, _)| code)
            .collect();
        assert_eq!(codes, ["E0207"], "{value}");
    }
}

#[test]
fn a_refused_call_gives_away_each_sink_argument_before_reading_the_next() {
    let declarations = "function ts(sink a: Int, b: Int) -> Int { return a + b; }\nfunction take2(sink a: Int, sink b: Int) -> Int { return a + b; }";
    for (call, wanted) in [
        (
            "let v = ts(sink x, x, 3);",
            vec![("E0103", 13), ("E0203", 24)],
        ),
        (
            "let v = take2(sink x, x);",
            vec![("E0202", 27), ("E0203", 27)],
        ),
        (
            "let v = ts(x, x);\n    let z = x;",
            vec![("E0202", 16), ("E0203", 19), ("E0203", 13)],
        ),
    ] {
        let body = format!("    var x = 1;\n    {call}");
        assert_eq!(found_in(declarations, "", &body), wanted, "{call}");
    }
}

fn sorted(found: Vec<(&'static str, u32)>) -> Vec<&'static str> {
    let mut codes: Vec<&'static str> = found.into_iter().map(|(code, _)| code).collect();
    codes.sort_unstable();
    codes
}

#[test]
fn a_parent_rejected_for_its_own_reason_adds_no_e0112_for_what_it_was_given() {
    let declarations =
        "function f(n: Int, b: Bool) {}\nenum C { A(Bool) }\nstruct P { a: Bool, b: Int }";
    for (value, wanted) in [
        ("f(true, None == None)", "E0100"),
        ("C.A(None == None, 0)", "E0109"),
        ("P { a: None == None }", "E0110"),
        ("get([None == None], [1][\"x\"])", "E0116"),
    ] {
        let statement = format!("    {value};");
        assert_eq!(
            sorted(found_in(declarations, "", &statement)),
            [wanted],
            "{value}"
        );
        for wrapper in [
            "{e}",
            "Ok({e})",
            "Some({e})",
            "[{e}]",
            "[{e}, 1]",
            "[1, {e}]",
        ] {
            let body = format!("    let x = {};", wrapper.replace("{e}", value));
            assert_eq!(
                sorted(found_in(declarations, "", &body)),
                [wanted],
                "{body}"
            );
        }
    }
    for control in ["None == None;", "get([], 0);"] {
        let body = format!("    {control}");
        assert_eq!(
            sorted(found_in(declarations, "", &body)),
            ["E0112"],
            "{control}"
        );
    }
}

fn handed(declarations: &str, body: &str) -> Vec<&'static str> {
    let source = format!("{declarations}\nfunction main(out: Stdout) {{ {body} }}");
    let program = parse(&source).unwrap_or_else(|_| panic!("parses:\n{source}"));
    match check(&program) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.iter().map(|d| d.code.id()).collect(),
    }
}

#[test]
fn a_handle_name_given_to_a_refused_call_is_still_an_argument() {
    let f = "function f(out: Stdout) {}";
    assert_eq!(handed("", "print(sink out, \"text\");"), ["E0207"]);
    assert_eq!(handed(f, "f(sink out);"), ["E0207"]);
    assert_eq!(handed("", "print(out, \"text\");"), NOTHING);
    assert_eq!(handed(f, "f(out);"), NOTHING);
    assert_eq!(handed("", "let x = out;"), ["E0122"]);
}

#[test]
fn an_expression_statement_defers_only_its_own_result() {
    assert_eq!(codes("Unit", "[];"), NOTHING);
    assert_eq!(codes("Unit", "None == None;"), ["E0112"]);
    assert_eq!(codes("Unit", "len([]);"), ["E0112"]);
    assert_eq!(found("Unit", "get([], 0);"), [("E0112", 5)]);
    assert_eq!(shaped_codes("C.B(None == None)"), ["E0109"]);
}

#[test]
fn a_question_mark_is_checked_and_lowered_with_the_function_error_type() {
    let returns = "Result[Bool, Bool]";
    for comparison in ["Ok(Err(-[][0])?) == Ok(1)", "Ok(1) == Ok(Err(-[][0])?)"] {
        let body = format!("return Ok({comparison});");
        assert_eq!(codes(returns, &body), ["E0100"], "{comparison}");
    }
    assert_eq!(codes(returns, "return Ok(Ok(1) == Ok(1));"), ["E0112"]);
    assert_eq!(codes("Unit", "let n = len([]);"), ["E0112"]);
}

#[test]
fn an_open_sum_compared_with_one_checks_on_either_side() {
    for sum in ["[][0] + [][0]", "Err(\"e\")? + Err(\"e\")?", "-[][0] + 1"] {
        for comparison in [format!("({sum}) == 1"), format!("1 == ({sum})")] {
            let body = format!("let b: Bool = {comparison}; return Ok(0);");
            assert!(checks("Result[Int, String]", &body), "{comparison}");
        }
    }
}

#[test]
fn the_argument_of_len_must_settle_on_its_own() {
    assert_eq!(found("Bool", "return len([]) == 0;"), [("E0112", 12)]);
    assert!(checks("Bool", "return len([1]) == 1;"));
}

#[test]
fn the_list_given_to_get_settles_once_whatever_waits_for_its_result() {
    assert_eq!(found("Unit", "let x = get([], 0);"), [("E0112", 13)]);
    assert!(checks("Unit", "let b = get([], 0) == Some(1);"));
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % bound as u64).expect("fits")
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

const SEED: u64 = 0x0147_5eed;
const LEAVES: [&str; 7] = ["1", "true", "\"s\"", "nope", "Err(\"e\")?", "None", "[]"];
const NUMERIC_LEAVES: [&str; 4] = ["1", "Err(\"e\")?", "[][0]", "(1 + 0)"];
const NESTED: [&str; 5] = ["+", "*", "==", "!=", "<"];
const SYMMETRIC: [&str; 4] = ["+", "*", "==", "!="];
const CONTEXTS: [&str; 4] = [
    "let v = {e};",
    "let n: Int = {e};",
    "let b: Bool = {e};",
    "let xs: List[Int] = {e};",
];

fn operand(rng: &mut Rng, leaves: &[&str], depth: usize) -> String {
    if depth == 0 || rng.below(4) == 0 {
        return rng.pick(leaves).to_string();
    }
    let inner = operand(rng, leaves, depth - 1);
    match rng.below(8) {
        0 => format!("(-({inner}))"),
        1 => format!("(not ({inner}))"),
        2 => format!("Ok({inner})"),
        3 => format!("Some({inner})"),
        4 => format!("Err({inner})"),
        5 => format!("[{inner}]"),
        6 => format!("[{inner}, {}]", operand(rng, leaves, depth - 1)),
        _ => format!(
            "({inner} {} {})",
            rng.pick(&NESTED),
            operand(rng, leaves, depth - 1)
        ),
    }
}

fn in_context(context: &str, expression: &str) -> Vec<&'static str> {
    let body = format!(
        "    {}\n    return Ok(0);",
        context.replace("{e}", expression)
    );
    codes("Result[Int, String]", &body)
}

fn compound(text: &str) -> bool {
    !LEAVES.contains(&text)
}

#[test]
fn reordering_effect_free_operands_never_changes_acceptance_or_codes() {
    let mut rng = Rng(SEED);
    let (mut groups, mut runs, mut with_a_compound, mut accepted) = (0, 0, 0, 0);
    let mut differences = Vec::new();
    for leaves in [&LEAVES[..], &NUMERIC_LEAVES[..]] {
        for _ in 0..1_500 {
            let (left, right) = (operand(&mut rng, leaves, 3), operand(&mut rng, leaves, 3));
            let op = rng.pick(&SYMMETRIC);
            for context in CONTEXTS {
                let one = in_context(context, &format!("({left}) {op} ({right})"));
                let other = in_context(context, &format!("({right}) {op} ({left})"));
                runs += 2;
                groups += 1;
                if compound(&left) || compound(&right) {
                    with_a_compound += 1;
                }
                if one.is_empty() {
                    accepted += 1;
                }
                if one != other {
                    differences.push(format!(
                        "{context} with ({left}) {op} ({right}): {one:?} against {other:?}"
                    ));
                }
            }
        }
        for _ in 0..500 {
            let items = [
                operand(&mut rng, leaves, 3),
                operand(&mut rng, leaves, 3),
                operand(&mut rng, leaves, 3),
            ];
            let orders = [
                [0, 1, 2],
                [0, 2, 1],
                [1, 0, 2],
                [1, 2, 0],
                [2, 0, 1],
                [2, 1, 0],
            ];
            for context in CONTEXTS {
                let seen: Vec<Vec<&str>> = orders
                    .iter()
                    .map(|order| {
                        let list = order.map(|at| items[at].as_str()).join(", ");
                        in_context(context, &format!("[{list}]"))
                    })
                    .collect();
                runs += 6;
                groups += 1;
                if items.iter().any(|item| compound(item)) {
                    with_a_compound += 1;
                }
                if seen[0].is_empty() {
                    accepted += 1;
                }
                if seen.iter().any(|codes| *codes != seen[0]) {
                    differences.push(format!("{context} with {items:?}: {seen:?}"));
                }
            }
        }
    }
    assert!(
        differences.is_empty(),
        "{} of {groups} groups differ:\n{}",
        differences.len(),
        differences[..differences.len().min(10)].join("\n")
    );
    assert_eq!(
        (groups, runs, with_a_compound, accepted),
        (16_000, 48_000, 15_540, 277)
    );
}

#[test]
fn a_failed_value_gives_the_same_codes_bare_in_ok_and_in_a_list() {
    let mut rng = Rng(SEED ^ 0xb);
    let (mut failed, mut runs) = (0, 0);
    let mut differences = Vec::new();
    while failed < 2_000 {
        let value = operand(&mut rng, &LEAVES, 3);
        if !value.contains("nope") {
            continue;
        }
        failed += 1;
        let bare = in_context("let v = {e};", &value);
        let wrapped = in_context("let v = Ok({e});", &value);
        let listed = in_context("let v = [{e}];", &value);
        runs += 3;
        assert!(bare.contains(&"E0101"), "{value}: {bare:?}");
        if bare != wrapped || bare != listed {
            differences.push(format!("{value}: {bare:?}, {wrapped:?}, {listed:?}"));
        }
    }
    assert_eq!(runs, 6_000);
    assert!(
        differences.is_empty(),
        "{} differ:\n{}",
        differences.len(),
        differences[..differences.len().min(10)].join("\n")
    );
}

#[test]
fn a_rejected_value_with_no_unknown_name_gives_the_same_codes_bare_in_ok_and_in_a_list() {
    let mut rng = Rng(SEED ^ 0x5);
    let (mut rejected, mut runs) = (0, 0);
    let mut differences = Vec::new();
    while rejected < 2_000 {
        let value = operand(&mut rng, &LEAVES, 3);
        if value.contains("nope") {
            continue;
        }
        let bare = in_context("let v = {e};", &value);
        runs += 1;
        if !bare.iter().any(|code| *code != "E0112") {
            continue;
        }
        rejected += 1;
        let wrapped = in_context("let v = Ok({e});", &value);
        let listed = in_context("let v = [{e}];", &value);
        runs += 2;
        if bare != wrapped || bare != listed {
            differences.push(format!("{value}: {bare:?}, {wrapped:?}, {listed:?}"));
        }
    }
    assert_eq!(runs, 8_450);
    assert!(
        differences.is_empty(),
        "{} differ:\n{}",
        differences.len(),
        differences[..differences.len().min(10)].join("\n")
    );
}

const OUTSIDE_RESULT_LEAVES: [&str; 6] = ["1", "true", "nope", "None", "[]", "[Ok(1)][0]?"];

#[test]
fn reordering_in_a_function_that_returns_no_result_never_changes_the_codes() {
    let mut rng = Rng(SEED ^ 0x10);
    let (mut groups, mut runs) = (0, 0);
    let mut differences = Vec::new();
    for _ in 0..1_000 {
        let (left, right) = (
            operand(&mut rng, &OUTSIDE_RESULT_LEAVES, 2),
            operand(&mut rng, &OUTSIDE_RESULT_LEAVES, 2),
        );
        let op = rng.pick(&SYMMETRIC);
        let one = codes("Unit", &format!("let v = ({left}) {op} ({right});"));
        let other = codes("Unit", &format!("let v = ({right}) {op} ({left});"));
        let listed = codes("Unit", &format!("let v = [{left}, {right}];"));
        let swapped = codes("Unit", &format!("let v = [{right}, {left}];"));
        groups += 2;
        runs += 4;
        if one != other || listed != swapped {
            differences.push(format!(
                "({left}) {op} ({right}): {one:?} against {other:?}; list {listed:?} against {swapped:?}"
            ));
        }
    }
    assert_eq!((groups, runs), (2_000, 4_000));
    assert!(
        differences.is_empty(),
        "{} of {groups} groups differ:\n{}",
        differences.len(),
        differences[..differences.len().min(10)].join("\n")
    );
}

#[test]
fn a_name_given_away_is_refused_after_it_in_every_operator_and_list() {
    let shapes = [
        "{a} + {b}",
        "{a} - {b}",
        "{a} * {b}",
        "{a} == {b}",
        "{a} != {b}",
        "{a} < {b}",
        "[{a}, {b}]",
        "[{a}, 1, {b}]",
        "[1, {a}, {b}]",
        "[{a}, {b}, 1]",
        "-({a}) + {b}",
        "Some({a}) == Some({b})",
        "[Some({a}), Some({b})]",
    ];
    let mut runs = 0;
    for shape in shapes {
        let given_first = shape.replace("{a}", "take(sink x)").replace("{b}", "x");
        let body = format!("    var x = 1;\n    let v = {given_first};\n    return 0;");
        let refused = found("Int", &body);
        let read_at = u32::try_from(given_first.rfind('x').expect("the read") + 13).expect("fits");
        assert_eq!(refused, [("E0203", read_at)], "{given_first}");
        let read_first = shape.replace("{a}", "x").replace("{b}", "take(sink x)");
        let body = format!("    var x = 1;\n    let v = {read_first};\n    return 0;");
        assert_eq!(found("Int", &body), [], "{read_first}");
        runs += 2;
    }
    assert_eq!(runs, 26);
}

fn found_in(declarations: &str, returns: &str, body: &str) -> Vec<(&'static str, u32)> {
    let source = format!("{declarations}\nfunction main(){returns} {{\n{body}\n}}");
    let program = parse(&source).unwrap_or_else(|_| panic!("parses:\n{source}"));
    match check(&program) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.code.id(), diagnostic.span.col))
            .collect(),
    }
}

const SHAPES: &str =
    "function f(n: Int) -> Int { return n; }\nstruct P { x: Int }\nenum C { A(Int), B }";

fn shaped_codes(value: &str) -> Vec<&'static str> {
    let body = format!("    let v = {value};\n    return Ok(0);");
    let mut codes: Vec<&'static str> = found_in(SHAPES, " -> Result[Int, String]", &body)
        .into_iter()
        .map(|(code, _)| code)
        .collect();
    codes.sort_unstable();
    codes
}

#[test]
fn a_rejected_call_struct_or_option_gives_the_same_codes_bare_and_wrapped() {
    let rejected = [
        ("f(true)", vec!["E0100"]),
        ("f(1, [])", vec!["E0103"]),
        ("f([])", vec!["E0100"]),
        ("P { x: true }", vec!["E0100"]),
        ("P { x: 1, x: 2 }", vec!["E0110"]),
        ("P { }", vec!["E0110"]),
        ("P { x: 1, y: [] }", vec!["E0110"]),
        ("Q { x: [] }", vec!["E0106"]),
        ("C.A(true)", vec!["E0100"]),
        ("C.B(1)", vec!["E0109"]),
        ("C.D([])", vec!["E0108"]),
        ("D.A([])", vec!["E0106"]),
        ("to_string(\"a\")", vec!["E0100"]),
        ("abs()", vec!["E0103"]),
        ("abs(1, [])", vec!["E0103"]),
        ("len(1)", vec!["E0100"]),
        ("nope([])", vec!["E0102"]),
        ("abs(true)", vec!["E0100"]),
        ("get([1], nope)", vec!["E0101"]),
        ("get([1], \"a\")", vec!["E0100"]),
        ("get(1, 0)", vec!["E0100"]),
        ("C.B([])", vec!["E0109"]),
        ("C.A(1, None)", vec!["E0109"]),
        ("C.B(None == None)", vec!["E0109"]),
        ("get([], 0, 1)", vec!["E0103"]),
        ("get([])", vec!["E0103"]),
        ("len([], 1)", vec!["E0103"]),
        ("get([], true)", vec!["E0100"]),
        ("get([], nope)", vec!["E0101"]),
        ("get(None, 0)", vec!["E0100"]),
        ("nope(len([]))", vec!["E0102"]),
        ("nope(None == None)", vec!["E0102"]),
        ("f(1, [] == [])", vec!["E0103"]),
        ("f(1, len([]))", vec!["E0103"]),
        ("P { x: 1, y: len([]) }", vec!["E0110"]),
        ("P { x: true, x: [] }", vec!["E0100", "E0110"]),
        ("C.B(None)", vec!["E0109"]),
        ("C.A(1, [])", vec!["E0109"]),
        ("len([], [])", vec!["E0103"]),
        ("abs(sink 1)", vec!["E0207"]),
        ("f(sink 1)", vec!["E0207"]),
        ("get([1], sink 0)", vec!["E0207"]),
        ("abs([1][\"x\"])", vec!["E0116"]),
        ("f([1][\"x\"])", vec!["E0116"]),
        ("get([1], [1][\"x\"])", vec!["E0116"]),
        ("f(5[0])", vec!["E0116"]),
        ("get([], sink 0)", vec!["E0207"]),
        ("len(sink [])", vec!["E0207"]),
        ("len(sink nope)", vec!["E0101", "E0207"]),
        ("abs(sink (None == None))", vec!["E0207"]),
        ("f(sink (None == None))", vec!["E0207"]),
        ("f(sink [None == None])", vec!["E0207"]),
        ("get([], sink (None == None))", vec!["E0207"]),
        ("get([None == None], sink 0)", vec!["E0207"]),
        ("f(sink nope)", vec!["E0101", "E0207"]),
    ];
    let mut runs = 0;
    for (value, expected) in rejected {
        assert_eq!(shaped_codes(value), expected, "{value}");
        for wrapper in ["Ok({e})", "Some({e})", "[{e}]", "[{e}, 1]", "[1, {e}]"] {
            let wrapped = wrapper.replace("{e}", value);
            assert_eq!(shaped_codes(&wrapped), expected, "{wrapped}");
            runs += 1;
        }
    }
    assert_eq!(runs, 275);
}

#[test]
fn a_value_returned_from_a_function_with_no_result_type_is_refused_once() {
    assert_eq!(found_in("", "", "    return [];"), [("E0100", 12)]);
    assert_eq!(found_in("", "", "    return None;"), [("E0100", 12)]);
    assert_eq!(found_in("", "", "    return 1;"), [("E0100", 12)]);
    assert_eq!(found_in("", "", "    return Ok(1);"), [("E0100", 12)]);
    for value in ["[] == []", "None == None", "[][0].x", "len([])"] {
        let body = format!("    return {value};");
        assert_eq!(found_in("", "", &body), [("E0100", 12)], "{value}");
    }
    assert_eq!(
        found_in("", "", "    return nope;"),
        [("E0100", 12), ("E0101", 12)]
    );
}

#[test]
fn a_list_that_is_not_a_place_is_refused_once_by_inout() {
    assert_eq!(found_in("", "", "    push(inout [], 1);"), [("E0206", 16)]);
    assert_eq!(found_in("", "", "    push(inout [1], 1);"), [("E0206", 16)]);
    assert_eq!(
        found_in("", "", "    push(inout nope, 1);"),
        [("E0101", 16)]
    );
    assert_eq!(
        found_in("", "", "    push(inout NOPE, 1);"),
        [("E0101", 16)]
    );
    assert_eq!(
        found_in("", "", "    let v = Ok(push(inout NOPE, 1));"),
        [("E0101", 27)]
    );
    let declarations = "function g(inout a: Int, b: Int) -> Int { return b; }";
    let unknown_constant = found_in(declarations, "", "    let v = g(inout NOPE, 1);");
    assert_eq!(unknown_constant, [("E0101", 21)]);
    for item in ["[]", "None", "-[][0]"] {
        let body = format!("    var n = 1;\n    push(inout n, {item});");
        assert_eq!(found_in("", "", &body), [("E0100", 16)], "{item}");
    }
    assert_eq!(
        found_in(
            "",
            "",
            "    var xs: List[Int] = [];\n    push(inout xs, 1);"
        ),
        []
    );
}

#[test]
fn equality_refuses_a_part_that_cannot_take_the_known_type_before_asking_for_one() {
    let bool_main = " -> Bool";
    for (body, at) in [
        ("    return Ok(-[][0]) == Ok(true);", 16),
        ("    return Ok(true) == Ok(-[][0]);", 28),
        ("    return Ok(-[][0]) != Ok(true);", 16),
        ("    return [-[][0]] == [true];", 14),
        ("    return Err(-[][0]) == Err(true);", 17),
    ] {
        assert_eq!(found_in("", bool_main, body), [("E0100", at)], "{body}");
    }
    for body in [
        "    return Ok(1) == Ok(1);",
        "    return Some(-[][0]) == None;",
        "    return Ok(-[][0]) == Err(\"e\");",
    ] {
        assert_eq!(found_in("", bool_main, body), [("E0112", 12)], "{body}");
    }
}

#[test]
fn a_target_that_is_not_a_place_is_refused_once() {
    let unparsed = parse("function main() { [] = 1; }").expect_err("a list literal is no target");
    assert_eq!(unparsed.code.id(), "P0001");
    let source = "function main() {\n    var xs: List[Int] = [];\n    xs = 1;\n}";
    let mut program = parse(source).expect("parses");
    let Item::Function(main) = &mut program.items[0] else {
        panic!("main is a function");
    };
    let StmtKind::Let { value: empty, .. } = main.body.stmts[0].kind.clone() else {
        panic!("the first statement is a var");
    };
    let StmtKind::Assign { target, .. } = &mut main.body.stmts[1].kind else {
        panic!("the second statement assigns");
    };
    *target = empty;
    let refused: Vec<(&str, u32, String)> = check(&program)
        .expect_err("a list literal is not a place")
        .iter()
        .map(|diagnostic| {
            let message = diagnostic.message.clone();
            (diagnostic.code.id(), diagnostic.span.col, message)
        })
        .collect();
    let message = "only a variable, a field of one or an item of one can be assigned";
    assert_eq!(refused, [("E0200", 25, message.to_string())]);
}
