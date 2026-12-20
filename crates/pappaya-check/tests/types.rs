use pappaya_check::check;
use pappaya_syntax::parse;

fn codes_of_whole_program(src: &str) -> Vec<&'static str> {
    check(&parse(src).expect("test program parses"))
        .err()
        .unwrap_or_default()
        .iter()
        .map(|d| d.code.id())
        .collect()
}

fn codes(src: &str) -> Vec<&'static str> {
    codes_of_whole_program(&format!("{src}\nfunction main() {{}}"))
}

#[test]
fn valid_program_has_no_errors() {
    let src = r#"
struct Item { name: String, count: Int }
enum Reply { Spoken(String), Silent }
let LIMIT = 3;
let RATE = 1.5;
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
    return "";
}
function words(text: String) -> List[String] {
    var out: List[String] = [];
    var none: Option[Int] = None;
    let first = get(split_words(text), 0);
    if len(text) > LIMIT and not contains(text, "x") {
        out = chars(text);
    } else if first == None {
        none = Some(clamp(1, 0, 2));
    }
    let n: Result[Int, String] = Ok(min(abs(-2), 4));
    let f = RATE * 2.0;
    let items = [Item { name: "a", count: 1 }, Item { count: 2, name: "b" }];
    let reply = Reply.Spoken(join(out, ","));
    return [to_string(len(items)), to_lower(trim(text))];
}
"#;
    assert_eq!(codes(src), Vec::<&str>::new());
}

#[test]
fn unknown_name_e0101() {
    assert_eq!(codes("function f() -> Int { return y; }"), ["E0101"]);
    assert_eq!(codes("function f() -> Int { return LIMIT; }"), ["E0101"]);
}

#[test]
fn unknown_function_e0102() {
    assert_eq!(codes("function f() { g(); }"), ["E0102"]);
}

#[test]
fn wrong_arg_count_e0103() {
    assert_eq!(
        codes("function g(a: Int) {} function f() { g(1, 2); }"),
        ["E0103"]
    );
    assert_eq!(
        codes("function f() -> Int { return len(\"a\", \"b\"); }"),
        ["E0103"]
    );
}

#[test]
fn unknown_field_e0104() {
    assert_eq!(
        codes("struct P { x: Int } function f(p: P) -> Int { return p.y; }"),
        ["E0104"]
    );
    assert_eq!(
        codes("function f(n: Int) -> Int { return n.y; }"),
        ["E0104"]
    );
}

#[test]
fn unknown_type_e0106() {
    assert_eq!(codes("function f(x: Thing) {}"), ["E0106"]);
    assert_eq!(codes("function f() { let x: List = [1]; }"), ["E0106"]);
    assert_eq!(codes("function f() { let x: Int[Int] = 1; }"), ["E0106"]);
}

#[test]
fn record_literal_fields_e0110() {
    let record = "struct P { x: Int, y: Int }";
    assert_eq!(
        codes(&format!(
            "{record} function f() -> P {{ return P {{ x: 1 }}; }}"
        )),
        ["E0110"]
    );
    assert_eq!(
        codes(&format!(
            "{record} function f() -> P {{ return P {{ x: 1, y: 2, z: 3 }}; }}"
        )),
        ["E0110"]
    );
    assert_eq!(
        codes(&format!(
            "{record} function f() -> P {{ return P {{ x: 1, x: 2, y: 3 }}; }}"
        )),
        ["E0110"]
    );
}

#[test]
fn condition_not_bool_e0111() {
    assert_eq!(
        codes("function f() { if 1 { } while \"a\" { } }"),
        ["E0111", "E0111"]
    );
}

#[test]
fn empty_list_needs_type_e0112() {
    assert_eq!(codes("function f() { var x = []; }"), ["E0112"]);
    assert_eq!(codes("function f() { let o = None; }"), ["E0112"]);
    assert_eq!(codes("function f() { let r = Ok(1); }"), ["E0112"]);
    assert_eq!(
        codes("function f() { var x: List[Int] = []; }"),
        Vec::<&str>::new()
    );
}

#[test]
fn duplicate_definition_e0113() {
    assert_eq!(codes("struct A { x: Int } enum A { B }"), ["E0113"]);
    assert_eq!(codes("function len() {}"), ["E0113"]);
    assert_eq!(codes("struct Option { x: Int }"), ["E0113"]);
    assert_eq!(codes("struct P { x: Int, x: Int }"), ["E0113"]);
    assert_eq!(codes("enum E { A, A }"), ["E0113"]);
    assert_eq!(codes("function g(a: Int, a: Int) {}"), ["E0113"]);
    assert_eq!(codes("function g(a: Int) { let a = 1; }"), ["E0113"]);
    assert_eq!(
        codes("function g() { let a = 1; if true { let a = 2; } }"),
        ["E0113"]
    );
    assert_eq!(
        codes("function g() { if true { let a = 1; } let a = 2; }"),
        Vec::<&str>::new()
    );
}

#[test]
fn for_needs_list_e0115() {
    assert_eq!(codes("function f() { for c in \"abc\" { } }"), ["E0115"]);
}

#[test]
fn bad_index_e0116() {
    assert_eq!(
        codes("function f(s: String) -> String { return s[0]; }"),
        ["E0116"]
    );
    assert_eq!(
        codes("function f(l: List[Int]) -> Int { return l[\"0\"]; }"),
        ["E0116"]
    );
}

#[test]
fn type_mismatch_e0100() {
    assert_eq!(codes("function f() { let x: Int = \"a\"; }"), ["E0100"]);
    assert_eq!(codes("function f() -> Bool { return 1 < 2.0; }"), ["E0100"]);
    assert_eq!(
        codes("function f() -> Bool { return 1 == \"1\"; }"),
        ["E0100"]
    );
    assert_eq!(
        codes("function f() -> Float { return 1.0 % 2.0; }"),
        ["E0100"]
    );
    assert_eq!(codes("function f() -> Bool { return not 1; }"), ["E0100"]);
    assert_eq!(
        codes("function f() { var n = 1; push(inout n, 2); }"),
        ["E0100"]
    );
}

#[test]
fn return_type_mismatch_e0100() {
    assert_eq!(codes("function f() -> Int { return; }"), ["E0100"]);
    assert_eq!(codes("function f() { return 1; }"), ["E0100"]);
    assert_eq!(codes("function f() -> Int { return \"a\"; }"), ["E0100"]);
}

#[test]
fn non_literal_const_e0401() {
    assert_eq!(
        codes("let L = f(); function f() -> Int { return 1; }"),
        ["E0401"]
    );
}

#[test]
fn string_plus_string_ok() {
    assert_eq!(
        codes("function f() -> String { return \"a\" + \"b\"; }"),
        Vec::<&str>::new()
    );
}

#[test]
fn int_plus_string_e0100() {
    assert_eq!(
        codes("function f() -> Int { return 1 + \"b\"; }"),
        ["E0100"]
    );
}

#[test]
fn two_errors_both_reported() {
    let diags = check(
        &parse("function main() {\n    let a: Int = \"x\";\n    let b: String = 2;\n}").unwrap(),
    )
    .expect_err("both lets are wrong");
    let found: Vec<(&str, u32)> = diags.iter().map(|d| (d.code.id(), d.span.line)).collect();
    assert_eq!(found, [("E0100", 2), ("E0100", 3)]);
}

#[test]
fn choice_options_are_checked() {
    let choice = "enum Reply { Spoken(String), Silent }";
    assert_eq!(
        codes(&format!(
            "{choice} function f() -> Reply {{ return Reply.Loud; }}"
        )),
        ["E0108"]
    );
    assert_eq!(
        codes(&format!(
            "{choice} function f() -> Reply {{ return Reply.Spoken; }}"
        )),
        ["E0109"]
    );
    assert_eq!(
        codes(&format!(
            "{choice} function f() -> Reply {{ return Reply.Spoken(1); }}"
        )),
        ["E0100"]
    );
    assert_eq!(codes("function f() { let x = Mood.Happy; }"), ["E0106"]);
}

#[test]
fn a_question_mark_checks_with_and_without_a_written_type() {
    assert!(
        codes("function f() -> Result[Int, String] { let n: Int = Ok(7)?; return Ok(n); }")
            .is_empty()
    );
    assert!(
        codes("function f() -> Result[Int, String] { let n = Ok(7)?; return Ok(n); }").is_empty()
    );
}

#[test]
fn list_items_complete_each_other_in_any_order() {
    for list in [
        "[None, Some(1)]",
        "[Some(1), None]",
        "[[], [1]]",
        "[Ok(1), Err(\"a\")]",
    ] {
        assert!(
            codes(&format!("function f() {{ let x = {list}; }}")).is_empty(),
            "{list}"
        );
    }
    assert_eq!(codes("function f() { let x = [None, None]; }"), ["E0112"]);
    assert_eq!(
        codes("function f() { let x = [None, Some(1), Some(\"a\")]; }"),
        ["E0100"]
    );
}

#[test]
fn none_before_an_operator_is_still_an_option() {
    for value in [
        "None - 1",
        "None * 2.5",
        "None < 1",
        "None == 1",
        "None + \"a\"",
    ] {
        assert_eq!(
            codes(&format!("function f() {{ let o = {value}; }}")),
            ["E0100"],
            "{value}"
        );
    }
    assert_eq!(
        codes("function f(x: Option[Int]) -> Bool { return None == x; }"),
        Vec::<&str>::new()
    );
}

#[test]
fn get_takes_its_item_type_from_the_list_not_from_the_expected_result() {
    assert_eq!(
        codes("function f() { let xs = [\"x\"]; let n: Option[Int] = get(xs, 0); }"),
        ["E0100"]
    );
    assert_eq!(
        codes("function f() -> Option[Int] { return get([], 0); }"),
        Vec::<&str>::new()
    );
}

#[test]
fn a_known_operand_must_suit_the_operator_even_beside_an_unknown_one() {
    assert_eq!(
        codes("function f() -> Result[Int, String] { let n = Err(\"e\")? % false; return Ok(0); }"),
        ["E0100"]
    );
    assert_eq!(
        codes("function f() { let n = missing + true; }"),
        ["E0101", "E0100"]
    );
    assert_eq!(codes("function f() { let n = missing + 1; }"), ["E0101"]);
    let program = parse("function main() { let n = missing * \"a\"; }").unwrap();
    let messages: Vec<String> = check(&program)
        .err()
        .unwrap_or_default()
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert_eq!(
        messages[1],
        "`*` needs two Ints or two Floats, found String"
    );
}

#[test]
fn a_local_needs_a_written_type_when_its_value_leaves_a_hole() {
    for value in ["Ok([])?", "Ok(None)?", "Ok(Err(1))?"] {
        assert_eq!(
            codes(&format!(
                "function f() -> Result[Int, String] {{ var y = {value}; return Ok(0); }}"
            )),
            ["E0112"],
            "{value}"
        );
    }
    assert_eq!(
        codes(
            "function f() -> Result[Int, String] { var y: List[String] = Ok([])?; return Ok(0); }"
        ),
        Vec::<&str>::new()
    );
    assert_eq!(codes("function f() { let y = [missing]; }"), ["E0101"]);
    assert_eq!(
        codes("function f() -> Result[Int, String] { Err(\"stop\")?; return Ok(0); }"),
        Vec::<&str>::new()
    );
}

#[test]
fn none_beside_a_known_operand_is_still_an_option() {
    assert_eq!(
        codes("function f() -> Int { return None - 1; }"),
        vec!["E0100"]
    );
    assert_eq!(
        codes("function f() -> Int { return 1 - None; }"),
        vec!["E0100"]
    );
    assert_eq!(
        codes("function f() -> Bool { return None == Some(1); }"),
        Vec::<&str>::new()
    );
}

#[test]
fn an_operand_with_no_known_type_says_what_it_needs_and_how_to_write_it() {
    let program = parse(
        "function main() -> Result[Int, String] { let c = Err(\"x\")? + Err(\"y\")?; return Ok(0); }",
    )
    .unwrap();
    let messages: Vec<String> = check(&program)
        .err()
        .unwrap_or_default()
        .into_iter()
        .map(|d| format!("{} {}", d.code.id(), d.message))
        .collect();
    assert_eq!(
        messages,
        [
            "E0112 cannot infer the type of the operands of `+`, which need two Ints, two Floats or two Strings; write the type, as in `let x: Int = ...;`"
        ]
    );
}

#[test]
fn handles_go_only_into_parameters_and_arguments() {
    assert!(
        codes("function show(out: Stdout, err: Stderr) { print(out, \"a\"); write(err, \"b\"); }")
            .is_empty()
    );
    assert_eq!(
        codes("function give(sink out: Stdout) { print(out, \"a\"); }"),
        ["E0123"]
    );
    assert_eq!(codes("function f(inout fs: Fs) {}"), ["E0123"]);
    assert_eq!(
        codes("function f() -> Result[Unit, String] { read_all(Err(\"stop\")?); return Ok(()); }"),
        ["E0122"]
    );
    assert_eq!(
        codes(
            "function f() -> Result[Unit, String] { print(Err(\"stop\")?, \"x\"); return Ok(()); }"
        ),
        ["E0122"]
    );
    assert_eq!(
        codes(
            "function g(out: Stdout) {} function f() -> Result[Unit, String] { g(Err(\"stop\")?); return Ok(()); }"
        ),
        ["E0122"]
    );
    assert_eq!(codes("function f(outs: List[Stdout]) {}"), ["E0122"]);
    assert_eq!(codes("function f(fs: Option[Fs]) {}"), ["E0122"]);
    assert_eq!(codes("function f() { let x: Stdin = 1; }"), ["E0122"]);
    assert_eq!(codes("enum Sink { To(Stderr) }"), ["E0122"]);
    assert_eq!(
        codes("function f(out: Stdout) { let xs = [out]; }"),
        ["E0122"]
    );
    assert_eq!(
        codes("function f(out: Stdout) -> Option[Int] { return Some(out); }"),
        ["E0122"]
    );
    assert_eq!(
        codes("function f(out: Stdout) { match out { _ => {} } }"),
        ["E0122"]
    );
    assert_eq!(
        codes("function f(fs: Fs) -> Int { return len(fs); }"),
        ["E0100"]
    );
    assert_eq!(
        codes("function f(fs: Fs) { write_file(fs, 1, \"x\"); }"),
        ["E0100"]
    );
    assert_eq!(
        codes("function f(out: Stdout) { print(out, 1); }"),
        ["E0100"]
    );
    assert_eq!(codes("function f(fs: Stdout[Int]) {}"), ["E0106"]);
}

#[test]
fn io_built_ins_return_io_errors() {
    assert!(
        codes(
            "function f(input: Stdin, fs: Fs) -> Result[String, IoError] {
            let line: Option[String] = read_line(input)?;
            let all: String = read_all(input)?;
            let unit: Unit = write_file(fs, \"p\", all)?;
            return read_file(fs, \"p\");
        }"
        )
        .is_empty()
    );
    assert_eq!(
        codes("function f(fs: Fs) -> Result[String, String] { return read_file(fs, \"p\"); }"),
        ["E0100"]
    );
}

#[test]
fn main_takes_only_what_the_host_gives() {
    assert!(
        codes_of_whole_program(
            "function main(fs: Fs, input: Stdin, args: List[String], err: Stderr, out: Stdout) {}"
        )
        .is_empty()
    );
    assert_eq!(
        codes_of_whole_program("function main(lines: List[Int]) {}"),
        ["E0121"]
    );
    assert_eq!(
        codes_of_whole_program("function main(a: Fs, b: Fs) {}"),
        ["E0124"]
    );
    assert_eq!(
        codes_of_whole_program("function main(a: Nope) {}"),
        ["E0106"]
    );
    assert_eq!(
        codes_of_whole_program("function main(a: List[Nope]) {}"),
        ["E0106"]
    );
    assert_eq!(
        codes_of_whole_program("function main(sink out: Stdout) {}"),
        ["E0123"]
    );
}

#[test]
fn the_unit_value_is_written_empty_brackets() {
    assert!(codes("function f() { let u: Unit = (); }").is_empty());
    assert_eq!(codes("function f() { return (); }"), ["E0100"]);
    assert!(codes("function f() -> Result[Unit, String] { return Ok(()); }").is_empty());
    assert_eq!(codes("function f() -> Int { return (); }"), ["E0100"]);
}

#[test]
fn a_mode_on_main_is_reported_once_and_in_the_right_words() {
    let messages = |src: &str| -> Vec<(&'static str, String)> {
        check(&parse(src).expect("test program parses"))
            .err()
            .unwrap_or_default()
            .into_iter()
            .map(|d| (d.code.id(), d.message))
            .collect()
    };
    let int = messages("function main(inout x: Int) {}");
    assert_eq!(
        int.iter().map(|(code, _)| *code).collect::<Vec<_>>(),
        ["E0121"]
    );
    let arguments = messages("function main(inout args: List[String]) {}");
    assert_eq!(arguments.len(), 1);
    assert_eq!(arguments[0].0, "E0123");
    assert!(!arguments[0].1.contains("handle"), "{}", arguments[0].1);
    let handle = messages("function main(sink out: Stdout) {}");
    assert!(handle[0].1.contains("handle"), "{}", handle[0].1);
}

#[test]
fn a_name_of_another_type_where_a_handle_is_expected_is_a_type_error() {
    assert_eq!(
        codes_of_whole_program("let K = 1;\nfunction main() { print(K, \"x\"); }"),
        ["E0100"]
    );
    assert_eq!(
        codes("function f() -> Result[String, IoError] { let n = 1; return read_all(n); }"),
        ["E0100"]
    );
    assert_eq!(
        codes("function g(fs: Fs) {} function f(out: Stdout) { g(out); }"),
        ["E0100"]
    );
}

fn checks_clean(src: &str) -> bool {
    check(&parse(src).expect("test program parses")).is_ok()
}

fn diagnostics_of(src: &str) -> Vec<(&'static str, u32, String)> {
    check(&parse(src).expect("test program parses"))
        .err()
        .unwrap_or_default()
        .iter()
        .map(|d| (d.code.id(), d.span.col, d.message.clone()))
        .collect()
}

fn both_orders(pairs: &[(&str, &str)]) -> Vec<String> {
    pairs
        .iter()
        .flat_map(|(a, b)| {
            ["==", "!="]
                .into_iter()
                .flat_map(move |op| [format!("{a} {op} {b}"), format!("{b} {op} {a}")])
        })
        .collect()
}

#[test]
fn equality_takes_the_type_from_either_side_whatever_the_order() {
    let pairs = [
        ("[None]", "[Some(1)]"),
        ("Some(None)", "Some(Some(1))"),
        ("[[]]", "[[1]]"),
        ("[Ok(1)]", "[Err(\"no\")]"),
        ("Ok(1)", "Err(\"no\")"),
        ("get([], 0)", "Some(1)"),
        ("[get([], 0)]", "[Some(1)]"),
        ("Some(Ok(1))", "get([Err(\"e\")], 0)"),
        ("[None][0]", "Some(1)"),
        ("[[None]][0]", "[Some(1)]"),
    ];
    for comparison in both_orders(&pairs) {
        let src = format!("function main() -> Bool {{ return {comparison}; }}");
        assert!(
            checks_clean(&src),
            "{comparison}: {:?}",
            diagnostics_of(&src)
        );
    }
}

#[test]
fn equality_refuses_a_type_neither_side_gives_in_either_order() {
    let pairs = [
        ("None", "None"),
        ("[None]", "[None]"),
        ("[]", "[]"),
        ("Some(None)", "None"),
        ("Ok(1)", "Ok(1)"),
        ("Err(\"a\")", "Err(\"b\")"),
    ];
    for comparison in both_orders(&pairs) {
        let src = format!("function main() -> Bool {{ return {comparison}; }}");
        let found: Vec<_> = diagnostics_of(&src)
            .into_iter()
            .map(|(code, col, _)| (code, col))
            .collect();
        assert_eq!(found, [("E0112", 34)], "{comparison}");
    }
    for comparison in [
        "Err(\"e\")? == None",
        "None == Err(\"e\")?",
        "Err(\"e\")? != None",
        "None != Err(\"e\")?",
    ] {
        let src = format!("function main() -> Result[Bool, String] {{ return Ok({comparison}); }}");
        let found: Vec<_> = diagnostics_of(&src)
            .into_iter()
            .map(|(code, col, _)| (code, col))
            .collect();
        assert_eq!(found, [("E0112", 53)], "{comparison}");
    }
}

#[test]
fn a_type_already_refused_is_not_reported_again_as_unknown() {
    let found: Vec<_> = diagnostics_of(
        "function f(x: Option[Missing]) -> Bool { return x == x; }\nfunction main() {}",
    )
    .into_iter()
    .map(|(code, _, _)| code)
    .collect();
    assert_eq!(found, ["E0106"]);
}

#[test]
fn one_mistake_gives_one_diagnostic_even_where_a_hole_meets_it_later() {
    let only = |src: String, code: &str| {
        let found: Vec<_> = diagnostics_of(&src)
            .into_iter()
            .map(|(found, _, _)| found)
            .collect();
        assert_eq!(found, [code], "{src}");
    };
    let refused = [
        ("Missing", "x == None"),
        ("Missing", "None == x"),
        ("Missing", "x == []"),
        ("Missing", "[] == x"),
        ("Option[Missing]", "x == Some(None)"),
        ("Option[Missing]", "Some(None) == x"),
        ("Option[Missing]", "x == Some(Ok(1))"),
        ("Option[Missing]", "Some(Ok(1)) == x"),
        ("List[Missing]", "x == [None]"),
        ("List[Missing]", "[None] == x"),
        ("List[Missing]", "x == [[]]"),
        ("List[Missing]", "[[]] == x"),
    ];
    for (ty, test) in refused {
        only(
            format!("function f(x: {ty}) -> Bool {{ return {test}; }}\nfunction main() {{}}"),
            "E0106",
        );
    }
    for list in ["[x, None]", "[None, x]"] {
        only(
            format!(
                "function f(x: Missing) -> Int {{ let y = {list}; return 0; }}\nfunction main() {{}}"
            ),
            "E0106",
        );
    }
    let failed = [
        ("nope", "x == None"),
        ("nope", "[] == x"),
        ("nope", "x != Ok(1)"),
        ("[nope]", "x == [None]"),
        ("[None, nope]", "x == x"),
        ("[None, nope]", "x != []"),
        ("[[], nope]", "x == x"),
        ("[nope, None]", "x == x"),
    ];
    for (value, test) in failed {
        only(
            format!("function main() -> Bool {{ let x = {value}; return {test}; }}"),
            "E0101",
        );
    }
}

#[test]
fn a_get_on_either_side_of_a_list_learns_from_the_other_items() {
    for items in ["[get([], 0), Some(1)]", "[Some(1), get([], 0)]"] {
        let src =
            format!("function main() {{ let xs = {items}; let ys: List[Option[Int]] = xs; }}");
        assert!(checks_clean(&src), "{items}: {:?}", diagnostics_of(&src));
        let wrong =
            format!("function main() {{ let xs = {items}; let ys: List[Option[String]] = xs; }}");
        let codes: Vec<_> = diagnostics_of(&wrong)
            .into_iter()
            .map(|(code, _, _)| code)
            .collect();
        assert_eq!(codes, ["E0100"], "{items}");
    }
}

#[test]
fn a_hole_inside_a_wrapper_waits_for_a_later_list_item() {
    for (items, ty, wrong) in [
        (
            "[Some(None), Some(Some(1))]",
            "List[Option[Option[Int]]]",
            "List[Option[Option[String]]]",
        ),
        (
            "[Ok(None), Ok(Some(1)), Err(\"x\")]",
            "List[Result[Option[Int], String]]",
            "List[Result[Option[String], String]]",
        ),
        (
            "[Err(\"x\"), Ok(None), Ok(Some(1))]",
            "List[Result[Option[Int], String]]",
            "List[Result[Option[String], String]]",
        ),
        (
            "[Err(None), Err(Some(1)), Ok(0)]",
            "List[Result[Int, Option[Int]]]",
            "List[Result[Int, Option[String]]]",
        ),
    ] {
        let inferred = |declared: &str| {
            format!("function main() {{ let xs = {items}; let ys: {declared} = xs; }}")
        };
        assert!(
            checks_clean(&inferred(ty)),
            "{items}: {:?}",
            diagnostics_of(&inferred(ty))
        );
        let codes: Vec<_> = diagnostics_of(&inferred(wrong))
            .into_iter()
            .map(|(code, _, _)| code)
            .collect();
        assert_eq!(codes, ["E0100"], "{items} as {wrong}");
    }
}

#[test]
fn a_list_that_cannot_be_inferred_suggests_a_type_that_works() {
    let found = diagnostics_of("function main() { let xs = [Some(None)]; }");
    let [(code, _, message)] = found.as_slice() else {
        panic!("one diagnostic, found {found:?}");
    };
    assert_eq!(*code, "E0112");
    let suggested = message
        .split_once("let x: ")
        .and_then(|(_, rest)| rest.split_once(" = "))
        .map(|(ty, _)| ty)
        .expect("a suggested type");
    assert_eq!(suggested, "List[Option[Option[Int]]]");
    assert!(checks_clean(&format!(
        "function main() {{ let xs: {suggested} = [Some(None)]; }}"
    )));
}

#[test]
fn indexing_walking_or_matching_a_value_of_no_known_type_is_refused_where_it_happens() {
    let cases = [
        ("let b = (Err(\"e\")?)[0] == None; return Ok(b);", 13),
        (
            "for v in Err(\"e\")? { if v == None { return Ok(true); } } return Ok(false);",
            14,
        ),
        (
            "match Err(\"e\")? { Some(v) => { return Ok(v == None); } None => {} } return Ok(false);",
            11,
        ),
        ("let n = (Err(\"e\")?)[0]; return Ok(true);", 13),
        ("for v in Err(\"e\")? {} return Ok(true);", 14),
        ("match Err(\"e\")? { _ => {} } return Ok(true);", 11),
    ];
    for (body, column) in cases {
        let src = format!("function main() -> Result[Bool, String] {{\n    {body}\n}}");
        assert_eq!(codes_and_places(&src), [("E0112", 2, column)], "{src}");
    }
}

fn codes_and_columns(src: &str) -> Vec<(&'static str, u32)> {
    diagnostics_of(src)
        .into_iter()
        .map(|(code, col, _)| (code, col))
        .collect()
}

fn codes_and_places(src: &str) -> Vec<(&'static str, u32, u32)> {
    check(&parse(src).expect("test program parses"))
        .err()
        .unwrap_or_default()
        .iter()
        .map(|d| (d.code.id(), d.span.line, d.span.col))
        .collect()
}

#[test]
fn a_bad_name_in_a_list_hides_no_other_mismatch() {
    for (items, wanted) in [
        ("[None, nope, 1]", [("E0100", 28), ("E0101", 35)]),
        ("[None, 1, nope]", [("E0100", 28), ("E0101", 38)]),
    ] {
        let src = format!("function main() {{ let xs = {items}; }}");
        assert_eq!(codes_and_columns(&src), wanted, "{items}");
    }
}

#[test]
fn a_local_whose_type_could_not_be_inferred_is_reported_once() {
    let src = "function main() -> Result[Bool, String] { let x = Err(\"e\")?; return Ok(x == x); }";
    assert_eq!(codes_and_columns(src), [("E0112", 51)]);
}

#[test]
fn indexing_an_open_value_is_refused_where_the_value_is_declared() {
    let src = "function main() -> Result[Int, String] { let x = Err(\"e\")?[0]; return Ok(0); }";
    assert_eq!(codes_and_columns(src), [("E0112", 50)]);
}

#[test]
fn a_question_mark_on_an_open_value_still_needs_a_result_function() {
    for (src, column) in [
        ("function main() -> Int { return [][0]?; }", 33),
        ("function main() -> Bool { return true or [][0]?; }", 42),
        (
            "function main() -> Int { let n: Int = Err(\"e\")?; return n; }",
            39,
        ),
    ] {
        assert_eq!(codes_and_places(src), [("E0204", 1, column)], "{src}");
    }
}

#[test]
fn not_gives_a_bool_unless_its_operand_failed() {
    assert_eq!(
        codes_and_places("function main() -> Int { return not [][0]; }"),
        [("E0100", 1, 33)]
    );
    assert_eq!(
        codes_and_places("function main() -> Bool { return (not [][0]) == 1; }"),
        [("E0100", 1, 34)]
    );
    assert!(checks_clean(
        "function main() -> Bool { return not [][0]; }"
    ));
    assert_eq!(
        codes_and_places("function main() -> Int { return not nope; }"),
        [("E0101", 1, 37)]
    );
}

#[test]
fn a_binding_never_takes_a_part_left_open_inside_a_known_type() {
    let walked = "function main() -> Result[Int, String] {\n    for x in [Ok([])][0]? {\n        let i: Int = x;\n        let s: String = x;\n    }\n    return Ok(0);\n}";
    assert_eq!(codes_and_places(walked), [("E0112", 2, 14)]);
    let matched = "function main() -> Result[Int, String] {\n    match [Ok(None)][0]? {\n        Some(x) => { let i: Int = x; let s: String = x; }\n        None => {}\n    }\n    return Ok(0);\n}";
    assert_eq!(codes_and_places(matched), [("E0112", 2, 11)]);
}

#[test]
fn the_operand_of_minus_is_typed_by_the_other_side_in_either_order() {
    for comparison in ["1 == -Err(\"e\")?", "-Err(\"e\")? == 1"] {
        let src = format!("function main() -> Result[Bool, String] {{ return Ok({comparison}); }}");
        assert!(checks_clean(&src), "{comparison}");
    }
    for (comparison, column) in [("true == -Err(\"e\")?", 62), ("-Err(\"e\")? == true", 54)] {
        let src = format!("function main() -> Result[Bool, String] {{ return Ok({comparison}); }}");
        assert_eq!(
            codes_and_places(&src),
            [("E0100", 1, column)],
            "{comparison}"
        );
    }
    assert!(checks_clean(
        "function main() -> Result[Bool, String] { let n: Int = Err(\"e\")?; return Ok(1 == -n); }"
    ));
}

#[test]
fn every_open_value_is_reported_even_after_an_unrelated_error() {
    let cases = [
        ("for x in Err(\"e\")? {}", vec![("E0112", 1, 51)]),
        (
            "let bad = nope; for x in Err(\"e\")? {}",
            vec![("E0101", 1, 52), ("E0112", 1, 67)],
        ),
        (
            "for x in Err(\"a\")? {} for y in Err(\"b\")? {}",
            vec![("E0112", 1, 51), ("E0112", 1, 73)],
        ),
        (
            "let bad = nope; let b = (Err(\"e\")?)[0] == None;",
            vec![("E0101", 1, 52), ("E0112", 1, 66)],
        ),
        (
            "let bad = nope; let c = Err(\"x\")? + Err(\"y\")?;",
            vec![("E0101", 1, 52), ("E0112", 1, 66)],
        ),
    ];
    for (body, wanted) in cases {
        let src = format!("function main() -> Result[Int, String] {{ {body} return Ok(0); }}");
        assert_eq!(codes_and_places(&src), wanted, "{body}");
    }
}

#[test]
fn a_failed_operand_gives_the_same_diagnostics_in_either_order() {
    for comparison in [
        "Ok(x) == Ok(1)",
        "Ok(1) == Ok(x)",
        "Ok(x) != Ok(1)",
        "Ok(1) != Ok(x)",
    ] {
        let src = format!(
            "function f(x: Missing) -> Bool {{ return {comparison}; }} function main() {{}}"
        );
        assert_eq!(codes_and_places(&src), [("E0106", 1, 15)], "{comparison}");
    }
}
