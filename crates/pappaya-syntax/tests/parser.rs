use pappaya_syntax::ast::*;
use pappaya_syntax::{
    NameFault, is_lower_name, is_option_name, is_upper_name, lower_name_fault, parse, render,
};

pub const EXAMPLE: &str = r#"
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
"#;

fn code(src: &str) -> &'static str {
    parse(src).unwrap_err().code.id()
}

fn first_fn_body(src: &str) -> Vec<Stmt> {
    let p = parse(src).unwrap();
    match &p.items[0] {
        Item::Function(f) => f.body.stmts.clone(),
        _ => panic!("not a function"),
    }
}

fn returned_expr(src: &str) -> Expr {
    match &first_fn_body(src)[0].kind {
        StmtKind::Return(Some(e)) => e.clone(),
        other => panic!("not a return: {other:?}"),
    }
}

#[test]
fn parses_the_surface_example_without_effects() {
    let p = parse(EXAMPLE).unwrap();
    assert_eq!(p.items.len(), 12);
    let once = render(&p);
    let twice = render(&parse(&once).unwrap());
    assert_eq!(once, twice);
}

#[test]
fn precedence() {
    let e = returned_expr("function f() -> Bool { return a or b and not c == d + e * -f; }");

    assert_eq!(
        render_expr(&e),
        "(a or (b and (not (c == (d + (e * (- f)))))))"
    );
}

fn render_expr(e: &Expr) -> String {
    pappaya_syntax::render_expr(e)
}

#[test]
fn option_values() {
    let e = returned_expr("function f() -> Reply { return Reply.Spoken(x); }");
    match e.kind {
        ExprKind::Variant {
            choice,
            option,
            args,
        } => {
            assert_eq!(
                (choice.text.as_str(), option.text.as_str()),
                ("Reply", "Spoken")
            );
            assert_eq!(args.len(), 1);
        }
        other => panic!("{other:?}"),
    }
    let e = returned_expr("function f() -> Reply { return Reply.Silent; }");
    assert!(matches!(e.kind, ExprKind::Variant { ref args, .. } if args.is_empty()));
    let e = returned_expr("function f() -> Option[Int] { return Some(3); }");
    assert!(matches!(
        e.kind,
        ExprKind::Wrapped { wrapper: Wrapper::Some, ref value } if matches!(value.kind, ExprKind::Lit(Lit::Int(3)))
    ));
    let e = returned_expr("function f() -> Result[Int, Int] { return Err(1); }");
    assert!(matches!(
        e.kind,
        ExprKind::Wrapped {
            wrapper: Wrapper::Err,
            ..
        }
    ));
    let e = returned_expr("function f() -> Option[Int] { return None; }");
    assert!(matches!(e.kind, ExprKind::None));
    let e = returned_expr("function f() -> Int { return LIMIT; }");
    assert!(matches!(e.kind, ExprKind::Constant(ref n) if n.text == "LIMIT"));
}

fn patterns(src: &str) -> Vec<Pattern> {
    match &first_fn_body(src)[0].kind {
        StmtKind::Match { cases, .. } => cases.iter().map(|case| case.pattern.clone()).collect(),
        other => panic!("not a match: {other:?}"),
    }
}

#[test]
fn option_patterns() {
    let found = patterns(
        "function f(x: Int) { match x { Some(v) => {} Ok(_) => {} None => {} Reply.Spoken(_, t) => {} Reply.Silent => {} } }",
    );
    let [some, ok, none, spoken, silent] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert!(matches!(
        some,
        Pattern::Wrapped { wrapper: Wrapper::Some, bind: Some(v), .. } if v.text == "v"
    ));
    assert!(matches!(
        ok,
        Pattern::Wrapped {
            wrapper: Wrapper::Ok,
            bind: None,
            ..
        }
    ));
    assert!(matches!(none, Pattern::None(_)));
    match spoken {
        Pattern::Variant {
            choice,
            option,
            binds,
            ..
        } => {
            assert_eq!(
                (choice.text.as_str(), option.text.as_str()),
                ("Reply", "Spoken")
            );
            assert_eq!(binds.len(), 2);
            assert!(binds[0].is_none());
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(silent, Pattern::Variant { binds, .. } if binds.is_empty()));
}

#[test]
fn wrappers_are_named_as_written() {
    assert_eq!(Wrapper::Some.name(), "Some");
    assert_eq!(Wrapper::Ok.name(), "Ok");
    assert_eq!(Wrapper::Err.name(), "Err");
    assert_eq!(Wrapper::named("Ok"), Some(Wrapper::Ok));
    assert_eq!(Wrapper::named("None"), None);
}

fn operator(src: &str) -> BinOp {
    match returned_expr(&format!("function f() -> Bool {{ return {src}; }}")).kind {
        ExprKind::Binary { op, .. } => op,
        other => panic!("{other:?}"),
    }
}

#[test]
fn operators_are_grouped_by_kind() {
    assert_eq!(operator("a + b"), BinOp::Arith(Arith::Add));
    assert_eq!(operator("a % b"), BinOp::Arith(Arith::Rem));
    assert_eq!(operator("a <= b"), BinOp::Compare(Compare::Le));
    assert_eq!(operator("a != b"), BinOp::Equality(Equality::Ne));
    assert_eq!(operator("a or b"), BinOp::Logic(Logic::Or));
    assert_eq!(BinOp::Arith(Arith::Mul).symbol(), "*");
    assert_eq!(BinOp::Logic(Logic::And).symbol(), "and");
}

#[test]
fn record_literal_needs_field_colon() {
    let body = first_fn_body("function f() { if x < LIMIT { y = 1; } }");
    assert!(matches!(body[0].kind, StmtKind::If { .. }));
    let e = returned_expr("function f() -> Item { return Item { name: \"a\", count: 1 }; }");
    assert!(matches!(e.kind, ExprKind::Record { ref fields, .. } if fields.len() == 2));
}

#[test]
fn negative_literal() {
    let e = returned_expr("function f() -> Int { return -9223372036854775808; }");
    assert!(matches!(e.kind, ExprKind::Lit(Lit::Int(i64::MIN))));
}

#[test]
fn missing_semicolon_is_p0001() {
    let d = parse("function f() { let x = 1\n  let y = 2; }").unwrap_err();
    assert_eq!(d.code.id(), "P0001");
    assert_eq!((d.span.line, d.span.col), (1, 25));
    let fix = d.fix.unwrap();
    let [edit] = fix.edits.as_slice() else {
        panic!("expected one insertion");
    };
    assert_eq!(edit.span, d.span);
    assert_eq!(edit.replacement, ";");
}

#[test]
fn missing_semicolons_beside_new_statements_and_at_end_of_input() {
    for (before, after) in [
        ("function f() { let s = \"é😀\"", "\r\n let y = 2; }"),
        ("function f() { let x = 1", "\n (g()); }"),
        ("function f() { return", "\n let y = 2; }"),
        ("let MAX = 3", "\n\n"),
    ] {
        let source = format!("{before}{after}");
        let d = parse(&source).unwrap_err();
        assert_eq!(d.code.id(), "P0001", "{source}");
        let column = before.chars().count() + 1;
        assert_eq!((d.span.line, d.span.col as usize), (1, column), "{source}");
        assert_eq!((d.span.end_line, d.span.end_col as usize), (1, column));
        let fix = d.fix.unwrap();
        assert_eq!(fix.edits.len(), 1);
        assert_eq!(fix.edits[0].span, d.span);
        assert_eq!(fix.edits[0].replacement, ";");
        parse(&format!("{before};{after}")).unwrap();
    }
}

#[test]
fn complete_expressions_continue_across_line_breaks() {
    for statement in ["let x = a\n(b);", "let x = a\n-b;", "return\ng();"] {
        parse(&format!("function f() {{ {statement} }}")).unwrap();
    }
}

#[test]
fn missing_semicolons_leave_other_faults_alone() {
    for (source, expected) in [
        ("function f() { let a = 1 //", "P0009"),
        ("function f() { let a = 1 @", "P0003"),
        ("function f() { let a = 1 , }", "P0001"),
        ("function f() { let a = P(1); }", "P0001"),
        ("function f() { let a = g()(h); }", "P0001"),
    ] {
        let error = parse(source).unwrap_err();
        assert_eq!(error.code.id(), expected, "{source}");
        assert!(error.fix.is_none(), "{source}");
    }
}

#[test]
fn comparisons_do_not_chain() {
    assert_eq!(code("function f() -> Bool { return a < b < c; }"), "P0001");
}

#[test]
fn nested_pattern_is_p0001() {
    assert_eq!(
        code("function f() { match x { Some(Ok(y)) => { } _ => { } } }"),
        "P0001"
    );
}

#[test]
fn empty_option_parens_is_p0001() {
    assert_eq!(
        code("function f() -> Reply { return Reply.Silent(); }"),
        "P0001"
    );
}

#[test]
fn naming_case_is_enforced() {
    assert_eq!(code("struct item { a: Int }"), "P0001");
    assert_eq!(code("function F() { }"), "P0001");
}

#[test]
fn assignment_target_must_be_a_place() {
    assert_eq!(code("function f() { g() = 1; }"), "P0001");
    let body = first_fn_body("function f() { a.b[0].c = 1; }");
    assert!(matches!(body[0].kind, StmtKind::Assign { .. }));
}

#[test]
fn top_level_var_parses_for_the_checker() {
    let p = parse("var COUNT = 0;").unwrap();
    assert!(matches!(&p.items[0], Item::Const(c) if c.mutable));
}

#[test]
fn trailing_commas_only_where_the_grammar_allows_them() {
    let rejected = [
        "function f(a: Int,) { }",
        "function f() { g(1,); }",
        "function f() { let r = Reply.Spoken(\"a\",); }",
        "function f() { let o = Some(1,); }",
        "function f(xs: List[Int,]) { }",
        "enum Reply { Spoken(String,) }",
        "enum Reply { Spoken() }",
        "function f(xs: List[]) { }",
        "function f(r: Reply) { match r { Reply.Spoken(a,) => { } } }",
    ];
    for src in rejected {
        assert_eq!(
            parse(src).map(|_| ()).unwrap_err().code.id(),
            "P0001",
            "{src}"
        );
    }
    let accepted = [
        "struct P { x: Int, }",
        "enum E { A, B, }",
        "function f() { let p = P { x: 1, }; let xs = [1, 2,]; g(); }",
    ];
    for src in accepted {
        assert!(parse(src).is_ok(), "{src}");
    }
}

#[test]
fn an_uppercase_name_cannot_be_called() {
    assert_eq!(code("struct P { }\nfunction main() { P(); }"), "P0001");
    assert_eq!(code("function main() -> Int { return Foo(1); }"), "P0001");
}

#[test]
fn an_assignment_target_starts_with_a_lowercase_name() {
    assert_eq!(
        code("function main() { var xs = [0]; (xs)[0] = 1; }"),
        "P0001"
    );
    let at_the_equals = parse("function main() { var a = 1; a + 1 = 2; }").unwrap_err();
    assert_eq!(
        (at_the_equals.code.id(), at_the_equals.span.col),
        ("P0001", 36)
    );
}

#[test]
fn a_control_header_never_starts_a_record_literal() {
    for src in [
        "let LIMIT = 3;\nfunction main() { if 1 < LIMIT {} }",
        "let FLAG = true;\nfunction main() { while FLAG {} }",
        "let L = 3;\nfunction main() { for x in L {} }",
        "let K = 1;\nfunction main() { match K { _ => {} } }",
    ] {
        assert!(parse(src).is_ok(), "{src}");
    }
    let parenthesized = "struct P { }\nfunction main() { if P {} == (P {}) { } }";
    assert_eq!(code(parenthesized), "P0001");
    assert!(parse("struct P { }\nfunction main() { if (P {}) == (P {}) { } }").is_ok());
}

#[test]
fn the_first_syntax_error_in_source_order_wins() {
    let found = parse("function main( { @").unwrap_err();
    assert_eq!((found.code.id(), found.span.col), ("P0001", 16));
    let lexical = parse("function main() {}\n@").unwrap_err();
    assert_eq!((lexical.code.id(), lexical.span.line), ("P0003", 2));
}

#[test]
fn a_comment_that_cuts_a_record_literal_short_is_p0009() {
    let message = "`//` is comment syntax, and Pappaya has no comments; describe what this file does in its folder's README.md instead";
    for (program, col) in [
        (
            "struct Point { x: Int }\nfunction main() -> Int { let p = Point { // note\n    x: 7 }; return p.x; }\n",
            42,
        ),
        (
            "struct Point { x: Int }\nfunction main() -> Int { let p = Point { x // note\n    : 7 }; return p.x; }\n",
            44,
        ),
    ] {
        let error = parse(program).unwrap_err();
        assert_eq!(error.code.id(), "P0009", "{program:?}");
        assert_eq!(
            (
                error.span.line,
                error.span.col,
                error.span.end_line,
                error.span.end_col
            ),
            (2, col, 2, col + 2),
            "{program:?}"
        );
        assert_eq!(error.message, message, "{program:?}");
    }
    for (field, col) in [("naïve", 21), ("x$", 22), ("@", 21)] {
        let program = format!(
            "struct Point {{ x: Int }}\nfunction main() -> Int {{\n    let q = Point {{ {field}: 1 }};\n    return 0;\n}}\n"
        );
        let error = parse(&program).unwrap_err();
        assert_eq!(
            (error.code.id(), error.span.line, error.span.col),
            ("P0003", 3, col),
            "{program:?}"
        );
    }
    let escape = parse("struct Point { x: Int }\nfunction main() -> Int {\n    let pp = 1; let quantities = Point { \"a\\q\" }; }\n").unwrap_err();
    assert_eq!(
        (escape.code.id(), escape.span.line, escape.span.col),
        ("P0001", 3, 40)
    );
    for (rest, lexical) in [
        ("\"abc", "P0002"),
        ("99999999999999999999999", "P0006"),
        ("once", "P0007"),
    ] {
        let program = format!(
            "struct Point {{ x: Int }}\nfunction main() -> Int {{\n    let pp = 1; let quantities = Point {{ {rest}\n"
        );
        let error = parse(&program).unwrap_err();
        assert_eq!(
            (error.code.id(), error.span.line, error.span.col),
            ("P0001", 3, 40),
            "{program:?}"
        );
        assert!(
            parse(&format!("function main() {{ {rest}\n"))
                .is_err_and(|alone| alone.code.id() == lexical),
            "{rest:?}"
        );
    }
    let earlier =
        parse("struct Point { x: Int }\nfunction main( -> Int { let p = Point { // note\n")
            .unwrap_err();
    assert_eq!((earlier.code.id(), earlier.span.line), ("P0001", 2));
}

#[test]
fn nesting_deeper_than_the_limit_is_p0008() {
    let nested = |depth: usize| {
        format!(
            "function main() -> Int {{ return {}1{}; }}",
            "(".repeat(depth),
            ")".repeat(depth)
        )
    };
    assert!(parse(&nested(99)).is_ok());
    assert_eq!(code(&nested(101)), "P0008");
    assert_eq!(code(&nested(200_000)), "P0008");
    let chain = format!(
        "function main() -> Int {{ return 1{}; }}",
        " + 1".repeat(97)
    );
    assert!(parse(&chain).is_ok());
    let chain = format!(
        "function main() -> Int {{ return 1{}; }}",
        " + 1".repeat(98)
    );
    assert_eq!(code(&chain), "P0008");
    let blocks = format!(
        "function main() {{ {}{} }}",
        "if true { ".repeat(5_000),
        "}".repeat(5_000)
    );
    assert_eq!(code(&blocks), "P0008");
    let lists = format!(
        "function main() {{ let x = {}{}; }}",
        "[".repeat(5_000),
        "]".repeat(5_000)
    );
    assert_eq!(code(&lists), "P0008");
    let unary = format!(
        "function main() -> Int {{ return {}1; }}",
        "- ".repeat(5_000)
    );
    assert_eq!(code(&unary), "P0008");
}

#[test]
fn float_literals_render_as_s1_syntax() {
    let src = "function main() -> List[Float] { return [10000000000000000.0, 0.00001, 1.5]; }";
    let rendered = render(&parse(src).unwrap());
    assert!(
        rendered.contains("[10000000000000000.0, 0.00001, 1.5]"),
        "{rendered}"
    );
    assert_eq!(render(&parse(&rendered).unwrap()), rendered);
}

#[test]
fn negation_renders_apart_from_a_negative_literal() {
    let src =
        "function main() -> List[Int] { return [10 -- 3, -3, - 3, 0 - -9223372036854775808]; }";
    let program = parse(src).unwrap();
    let rendered = render(&program);
    assert!(
        rendered.contains("[(10 - (- 3)), -3, (- 3), (0 - -9223372036854775808)]"),
        "{rendered}"
    );
    let reparsed = parse(&rendered).unwrap();
    assert_eq!(render(&reparsed), rendered);
}

#[test]
fn a_constant_value_renders_without_a_leading_parenthesis() {
    let src = "let A = 1 + 2 * 3 - 4;\nlet B = not x == y and z;\nlet C = - 3;\nlet D = -3;\nfunction main() {}";
    let rendered = render(&parse(src).unwrap());
    for line in [
        "let A = 1 + (2 * 3) - 4;",
        "let B = not (x == y) and z;",
        "let C = - 3;",
        "let D = -3;",
    ] {
        assert!(rendered.contains(line), "{line} in\n{rendered}");
    }
    assert_eq!(render(&parse(&rendered).unwrap()), rendered);
}

#[test]
fn an_unclosed_string_ends_before_a_windows_line_ending() {
    for body in ["\"ab", "\"ab\\"] {
        let lf = parse(&format!("function main() {{\n    {body}\n}}\n")).unwrap_err();
        let crlf = parse(&format!("function main() {{\r\n    {body}\r\n}}\r\n")).unwrap_err();
        assert_eq!(lf.code.id(), "P0002", "{body}");
        assert_eq!((crlf.code, crlf.span), (lf.code, lf.span), "{body}");
    }
}

#[test]
fn a_name_is_one_identifier_of_its_case() {
    for lower in ["len", "main", "_count", "price_2", "x"] {
        assert!(is_lower_name(lower), "{lower}");
        assert!(!is_upper_name(lower), "{lower}");
    }
    for upper in ["Shirt", "ExtraLarge", "Result_", "IoError"] {
        assert!(is_upper_name(upper), "{upper}");
        assert!(!is_lower_name(upper), "{upper}");
    }
    for neither in [
        "",
        "_",
        "let",
        "match",
        "once",
        "two words",
        "a.b",
        "1st",
        "x-y",
        "é",
    ] {
        assert!(!is_lower_name(neither), "{neither}");
        assert!(!is_upper_name(neither), "{neither}");
        assert!(!is_option_name(neither), "{neither}");
    }
    for wrapper in ["None", "Some", "Ok", "Err"] {
        assert!(
            !is_lower_name(wrapper) && !is_upper_name(wrapper),
            "{wrapper}"
        );
        assert!(is_option_name(wrapper), "{wrapper}");
    }
    assert!(is_option_name("Small"));
    assert!(!is_option_name("small"));
}

#[test]
fn a_spelling_that_is_not_one_word_is_not_one_name_whatever_its_parts() {
    let words = ["once", "let", "match", "count", "Price", "_x", "x1"];
    let mut tried = 0;
    for prefix in ["1", "9", "0x", "-", ".", "a.", "1_", "é", " "] {
        for word in words {
            let spelling = format!("{prefix}{word}");
            assert_eq!(
                lower_name_fault(&spelling),
                Some(NameFault::NotOneName),
                "{spelling}"
            );
            tried += 1;
        }
    }
    assert_eq!(tried, 63);
    assert_eq!(
        lower_name_fault("once"),
        Some(NameFault::ReservedForEffects)
    );
    assert_eq!(lower_name_fault("let"), Some(NameFault::Keyword));
    assert_eq!(lower_name_fault("Price"), Some(NameFault::StartsUpper));
    assert_eq!(lower_name_fault("_count"), None);
    assert_eq!(lower_name_fault("x1"), None);
}

#[test]
fn two_slashes_apart_are_two_divisions_and_the_second_has_no_left_side() {
    let error = parse("function f() -> Int { return 4 / /2; }").unwrap_err();
    assert_eq!((error.code.id(), error.span.col), ("P0001", 34));
    assert_eq!(code("function f() -> Int { return 4 // 2; }"), "P0009");
}
