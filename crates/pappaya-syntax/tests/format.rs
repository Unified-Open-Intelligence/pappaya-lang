use std::fs;
use std::path::{Path, PathBuf};

use pappaya_diag::{Code, Span};
use pappaya_syntax::lexer::{Tok, lex};
use pappaya_syntax::{FormatError, WIDTH, format, parse, respanned, same_program, shape, spans_of};

fn formatted(source: &str) -> String {
    let text = format(source).unwrap_or_else(|error| panic!("{error:?} for:\n{source}"));
    assert_eq!(
        shape(&parse(&text).expect("formatted text parses")),
        shape(&parse(source).expect("source parses")),
        "formatting changed the tree:\n{text}"
    );
    assert_eq!(
        format(&text).expect("formatted text formats"),
        text,
        "formatting twice changed the text"
    );
    text
}

#[test]
fn an_empty_file_stays_empty() {
    assert_eq!(formatted(""), "");
    assert_eq!(formatted(" \n\t\r\n"), "");
}

#[test]
fn items_are_one_blank_line_apart_and_the_file_ends_with_one_newline() {
    assert_eq!(
        formatted("struct P{x:Int,y:Int}enum E{A,B(Int,String)}function main(){}"),
        "struct P {\n    x: Int,\n    y: Int,\n}\n\nenum E {\n    A,\n    B(Int, String),\n}\n\nfunction main() {}\n"
    );
    assert_eq!(formatted("struct Empty { }"), "struct Empty {}\n");
}

#[test]
fn constants_keep_the_authors_grouping() {
    assert_eq!(
        formatted("let A = 1;\nlet B = -2;\n\n\n\nlet C = \"c\";\nfunction main() {}"),
        "let A = 1;\nlet B = -2;\n\nlet C = \"c\";\n\nfunction main() {}\n"
    );
}

#[test]
fn statements_are_one_per_line_with_at_most_one_blank_line_kept() {
    assert_eq!(
        formatted("function main() {\n\n  let a = 1; let b = 2;\n\n\n  var c = 3;\n  c = a;\n\n}"),
        "function main() {\n    let a = 1;\n    let b = 2;\n\n    var c = 3;\n    c = a;\n}\n"
    );
}

#[test]
fn control_flow_has_one_layout() {
    assert_eq!(
        formatted(
            "function main(xs: List[Int]) -> Int { if xs == [] { return 0; } else if len(xs) > 2 { return 2; } else { } while true { } for x in xs { return x; } match get(xs, 0) { Some(v) => { return v; } None => { } } return 1; }"
        ),
        "function main(xs: List[Int]) -> Int {
    if xs == [] {
        return 0;
    } else if len(xs) > 2 {
        return 2;
    } else {}
    while true {}
    for x in xs {
        return x;
    }
    match get(xs, 0) {
        Some(v) => {
            return v;
        }
        None => {}
    }
    return 1;
}
"
    );
}

#[test]
fn parentheses_are_only_where_precedence_needs_them() {
    let cases = [
        ("((a + b)) * c", "(a + b) * c"),
        ("a + (b * c)", "a + b * c"),
        ("a - (b - c)", "a - (b - c)"),
        ("(a - b) - c", "a - b - c"),
        ("(a < b) == (c < d)", "(a < b) == (c < d)"),
        ("not (a and b)", "not (a and b)"),
        ("(not a) and b", "not a and b"),
        ("not (a == b)", "not a == b"),
        ("a == (not b)", "a == (not b)"),
        ("(a or b) and c", "(a or b) and c"),
        ("-(a * b)", "-(a * b)"),
        ("(-a).x", "(-a).x"),
        ("-(a.x)", "-a.x"),
        ("(a + b)[0]?", "(a + b)[0]?"),
        ("- -a", "- -a"),
    ];
    for (written, canonical) in cases {
        assert_eq!(
            formatted(&format!("function main() {{ let v = {written}; }}")),
            format!("function main() {{\n    let v = {canonical};\n}}\n"),
            "{written}"
        );
    }
}

#[test]
fn negation_of_a_number_never_merges_into_a_negative_literal() {
    assert_eq!(
        formatted("function main() { let v = [-(3), -3, - -3, -(1.5).x, x-1]; }"),
        "function main() {\n    let v = [- 3, -3, - -3, - 1.5.x, x - 1];\n}\n"
    );
}

#[test]
fn a_record_literal_on_a_header_surface_is_wrapped_in_parentheses() {
    assert_eq!(
        formatted(
            "function main() { if (P { x: 1 } == p) { } while f(P { x: 1 }) { } for i in (P { x: [1] }).x { } }"
        ),
        "function main() {\n    if (P { x: 1 } == p) {}\n    while f(P { x: 1 }) {}\n    for i in (P { x: [1] }.x) {}\n}\n"
    );
}

#[test]
fn long_lists_break_one_item_per_line_with_a_trailing_comma_where_the_grammar_allows_one() {
    assert_eq!(
        formatted(
            "function main() { let r = Item { name: \"a very long name that goes on\", count: 1234567, tags: [\"one\", \"two\", \"three\"] }; }"
        ),
        "function main() {
    let r = Item {
        name: \"a very long name that goes on\",
        count: 1234567,
        tags: [\"one\", \"two\", \"three\"],
    };
}
"
    );
    assert_eq!(
        formatted(
            "function main() { return compute_the_value(first_parameter, second_parameter, third_parameter, another_argument_here); }"
        ),
        "function main() {
    return compute_the_value(
        first_parameter,
        second_parameter,
        third_parameter,
        another_argument_here
    );
}
"
    );
}

#[test]
fn a_long_signature_puts_each_parameter_on_its_own_line() {
    assert_eq!(
        formatted(
            "function very_long_function_name(first_parameter: Int, inout second_parameter: List[String], sink third: Int) -> Result[Option[Int], IoError] { }"
        ),
        "function very_long_function_name(
    first_parameter: Int,
    inout second_parameter: List[String],
    sink third: Int
) -> Result[Option[Int], IoError] {}
"
    );
}

#[test]
fn a_long_condition_breaks_before_its_operators_and_puts_the_brace_on_its_own_line() {
    assert_eq!(
        formatted(
            "function main() { if first_value_is_quite_long_indeed > 3 and second_value_is_quite_long_indeed < 4 or not done_already_today { return; } }"
        ),
        "function main() {
    if first_value_is_quite_long_indeed > 3 and second_value_is_quite_long_indeed < 4
        or not done_already_today
    {
        return;
    }
}
"
    );
}

#[test]
fn lines_stay_within_the_width_when_they_can() {
    let items: Vec<String> = (0..40).map(|n| format!("item_number_{n}")).collect();
    let text = formatted(&format!(
        "function main() {{ let v = [{}]; let w = {}; }}",
        items.join(", "),
        items.join(" + ")
    ));
    for line in text.lines() {
        assert!(line.chars().count() <= WIDTH, "too long: {line}");
        assert_eq!(line, line.trim_end(), "trailing space: {line:?}");
    }
}

#[test]
fn literals_are_written_one_way() {
    assert_eq!(
        formatted("function main() { let v = [007, 1.50, \"tab\\there\", true, ( )]; }"),
        "function main() {\n    let v = [7, 1.5, \"tab\\there\", true, ()];\n}\n"
    );
}

#[test]
fn a_file_that_does_not_parse_is_refused_with_its_syntax_error() {
    match format("function main() { return 1 +; }") {
        Err(FormatError::Syntax(diagnostic)) => assert_eq!(diagnostic.code, Code::UnexpectedToken),
        other => panic!("expected a syntax error, got {other:?}"),
    }
}

#[test]
fn a_file_with_a_comment_is_refused_with_the_lexers_own_error() {
    match format("function main() {\n    let s = \"// kept\";  // dropped?\n}\n") {
        Err(FormatError::Syntax(diagnostic)) => {
            assert_eq!(diagnostic.code, Code::CommentNotAllowed);
            assert_eq!((diagnostic.span.line, diagnostic.span.col), (2, 25));
        }
        other => panic!("expected a comment refusal, got {other:?}"),
    }
}

#[test]
fn crlf_line_endings_become_lf() {
    assert_eq!(
        formatted("function main() {\r\n    return;\r\n}\r\n"),
        "function main() {\n    return;\n}\n"
    );
}

#[test]
fn shape_ignores_positions_but_not_text_that_looks_like_one() {
    let one = parse("function main() { let s = \"Span { line: 1 }\"; }").unwrap();
    let moved = parse("\n\nfunction main() {\n let s = \"Span { line: 1 }\";\n}").unwrap();
    let other = parse("function main() { let s = \"Span { line: 2 }\"; }").unwrap();
    assert_eq!(shape(&one), shape(&moved));
    assert_ne!(shape(&one), shape(&other));
    let whole = |line: u32| {
        format!(
            "function main() {{ let s = \"Span {{ line: {line}, col: 1, end_line: 1, end_col: 1 }}\"; }}"
        )
    };
    let first = parse(&whole(1)).unwrap();
    let second = parse(&whole(2)).unwrap();
    assert_ne!(shape(&first), shape(&second));
    let quoted = parse(
        "function main() { let s = \"a \\\" Span { line: 1, col: 1, end_line: 1, end_col: 1 }\"; }",
    )
    .unwrap();
    let requoted = parse(
        "function main() { let s = \"a \\\" Span { line: 2, col: 1, end_line: 1, end_col: 1 }\"; }",
    )
    .unwrap();
    assert_ne!(shape(&quoted), shape(&requoted));
}

#[test]
fn a_long_option_payload_breaks_one_type_per_line() {
    let types = vec!["Int"; 25].join(", ");
    let expected = format!(
        "enum E {{\n    A(\n{}    ),\n    B,\n}}\n",
        "        Int,\n".repeat(24) + "        Int\n"
    );
    assert_eq!(formatted(&format!("enum E {{ A({types}), B }}")), expected);
}

#[test]
fn a_wrapped_value_breaks_inside_its_parentheses_when_too_long() {
    let long = "x".repeat(84);
    assert_eq!(
        formatted(&format!(
            "function f() -> Option[String] {{ return Some(\"{long}\"); }}"
        )),
        format!(
            "function f() -> Option[String] {{\n    return Some(\n        \"{long}\"\n    );\n}}\n"
        )
    );
}

const EVERY_KIND_OF_NODE: &str = "struct P {\n    x: Int,\n}\n\nenum E {\n    A,\n    B(List[Int], Option[String]),\n}\n\nlet K = -1.5;\n\nfunction f(inout xs: List[Int], sink p: P) -> Result[Int, IoError] {\n    var n: Int = -(xs[0] + K) * 2;\n    n = len(inout xs);\n    if not n > 1 and true {\n        return Ok(n);\n    } else if n == 0 {\n        while false {}\n    } else {}\n    for x in [1, 2] {\n        n = x % 3;\n    }\n    match g(P { x: 1 }.x)? {\n        Some(v) => {}\n        None => {}\n        E.B(a, _) => {}\n        \"s\" => {}\n        _ => {\n            return Err(E.A);\n        }\n    }\n    return Ok(());\n}\n";

#[test]
fn shape_erases_every_span_and_nothing_else() {
    let source = EVERY_KIND_OF_NODE;
    let program = parse(source).expect("the source parses");
    let moved = parse(&source.replace('\n', "\n\n").replace("    ", "  ")).expect("moved parses");
    assert_ne!(program, moved, "the two trees must differ in their spans");
    assert_eq!(shape(&program), shape(&moved));
    let tree = format!("{:?}", shape(&program).tree);
    let spans = tree.matches("Span {").count();
    assert!(
        spans > 100,
        "expected the tree to hold many spans, found {spans}"
    );
    assert_eq!(
        tree.matches(
            "Span { line: 0, col: 0, end_line: 0, end_col: 0, origin: 0, node: 0, sentence: None }"
        )
        .count(),
        spans,
        "a span was left in the shape:\n{tree}"
    );
    assert_eq!(shape(&program).float_bits, vec![(-1.5f64).to_bits()]);
}

#[test]
fn the_guard_refuses_a_candidate_that_parses_to_another_program() {
    let original = parse("function main() -> Int { return 1 + 2; }").unwrap();
    assert!(matches!(
        same_program(&original, "function main() -> Int { return 1 - 2; }"),
        Err(FormatError::Changed)
    ));
    let zero = parse("function main() { let v = 0.0; }").unwrap();
    let minus_zero = "function main() { let v = -0.0; }";
    assert_ne!(
        shape(&parse(minus_zero).expect("the -0.0 candidate parses")),
        shape(&zero)
    );
    assert!(matches!(
        same_program(&zero, minus_zero),
        Err(FormatError::Changed)
    ));
}

#[test]
fn the_guard_refuses_a_candidate_that_does_not_parse() {
    let original = parse("function main() -> Int { return 1 + 2; }").unwrap();
    assert!(matches!(
        same_program(&original, "function main() -> Int { return 1 +; }"),
        Err(FormatError::Changed)
    ));
    assert!(matches!(
        same_program(&original, ""),
        Err(FormatError::Changed)
    ));
}

#[test]
fn the_guard_accepts_the_same_program_in_another_layout() {
    let original = parse("function main() -> Int { return 1 + 2; }").unwrap();
    assert!(
        same_program(
            &original,
            "\n\nfunction main()\n    -> Int\n{\n\n  return (1) + (2);\n}"
        )
        .is_ok()
    );
}

#[test]
fn a_signature_with_no_parameters_breaks_before_a_long_return_type() {
    let name = "f".repeat(46);
    let ty = format!("R{}", "x".repeat(49));
    let text = formatted(&format!("function {name}() -> {ty} {{ return; }}"));
    assert_width_kept(&text);
    assert_eq!(
        text,
        format!("function {name}(\n) -> {ty} {{\n    return;\n}}\n")
    );
    assert!(text.lines().all(|line| line.chars().count() <= WIDTH));
    assert_eq!(
        formatted("function main() -> Int {}"),
        "function main() -> Int {}\n"
    );
}

#[test]
fn an_empty_pair_of_brackets_is_written_whole_even_past_the_width() {
    let call = "a".repeat(87);
    let list = "b".repeat(87);
    let record = "P".repeat(85);
    let declared = "Q".repeat(91);
    let choice = "E".repeat(85);
    for (source, line) in [
        (
            format!(
                "function {call}() -> Int {{ return 1; }}\nfunction main() -> Int {{ return {call}(); }}"
            ),
            format!("    return {call}();"),
        ),
        (
            format!("function main() -> Int {{ let {list} = []; return 0; }}"),
            format!("    let {list} = [];"),
        ),
        (
            format!(
                "struct {record} {{}}\nfunction main() -> Int {{ let p = {record} {{}}; return 0; }}"
            ),
            format!("    let p = {record} {{}};"),
        ),
        (
            format!("struct {declared} {{}}\nfunction main() -> Int {{ return 0; }}"),
            format!("struct {declared} {{}}"),
        ),
        (
            format!(
                "enum {choice} {{ B }}\nfunction main(x: {choice}) -> Int {{ match x {{ {choice}.B => {{}} }} return 0; }}"
            ),
            format!("        {choice}.B => {{}}"),
        ),
    ] {
        let text = formatted(&source);
        assert_width_kept(&text);
        assert_eq!(line.chars().count(), WIDTH + 1, "{line}");
        assert!(
            text.lines().any(|written| written == line),
            "{line:?} not in:\n{text}"
        );
    }
}

#[test]
fn indentation_alone_can_pass_the_width() {
    const DEPTH: usize = 26;
    let text = formatted(&format!(
        "function main() {{ {} return; {} }}",
        "if true { ".repeat(DEPTH),
        "} ".repeat(DEPTH)
    ));
    let mut expected = String::from("function main() {\n");
    for level in 1..=DEPTH {
        let pad = " ".repeat(4 * level);
        if pad.len() + "if true {".len() <= WIDTH {
            expected += &format!("{pad}if true {{\n");
        } else {
            expected += &format!("{pad}if true\n{pad}{{\n");
        }
    }
    expected += &format!("{}return;\n", " ".repeat(4 * (DEPTH + 1)));
    for level in (0..=DEPTH).rev() {
        expected += &format!("{}}}\n", " ".repeat(4 * level));
    }
    assert_eq!(text, expected);
    let longest = text.lines().map(|line| line.chars().count()).max();
    assert_eq!(longest, Some(4 * (DEPTH + 1) + "return;".len()));
    for line in text.lines().filter(|line| line.chars().count() > WIDTH) {
        assert!(
            ["if true", "{", "}", "return;"].contains(&line.trim_start()),
            "only indentation may push this line past the width: {line:?}"
        );
    }
    assert_width_kept(&text);
}

#[test]
fn a_float_is_written_with_all_its_digits_even_past_the_width() {
    let digits = format!("1{}.0", "0".repeat(300));
    let text = formatted(&format!("function main() {{ let v = [{digits}, 2.5]; }}"));
    assert_eq!(
        text,
        format!("function main() {{\n    let v = [\n        {digits},\n        2.5,\n    ];\n}}\n")
    );
    let over: Vec<&str> = text
        .lines()
        .filter(|line| line.chars().count() > WIDTH)
        .collect();
    assert_eq!(over, [format!("        {digits},")]);
    assert_width_kept(&text);
}

#[test]
fn repository_programs_pass_the_width_only_where_no_break_is_left() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut programs = Vec::new();
    for folder in ["conformance", "examples", "spec/english-conformance"] {
        strict_programs(&root.join(folder), &mut programs);
    }
    let mut formatted_count = 0;
    for path in &programs {
        let source = fs::read_to_string(path).expect("a program reads");
        if parse(&source).is_err() {
            continue;
        }
        let text = format(&source).unwrap_or_else(|error| panic!("{error:?}: {}", path.display()));
        assert_width_kept(&text);
        formatted_count += 1;
    }
    assert!(
        formatted_count >= 250,
        "only {formatted_count} programs formatted"
    );
}

#[test]
fn the_width_check_finds_every_break_left_on_a_long_line() {
    let long = "n".repeat(WIDTH);
    for (stretch, place) in [
        (
            format!("let v = f({long}, b);"),
            "the break after an opening bracket",
        ),
        (
            format!("return {long} + 1;"),
            "the break before an operator",
        ),
        (
            format!("return not a and {long};"),
            "the break before an operator",
        ),
        (
            format!("let v = [{long}];"),
            "the break after an opening bracket",
        ),
        (
            format!("let v = P {{ x: {long} }};"),
            "the break after an opening bracket",
        ),
        (
            format!("function {long}() -> Int {{"),
            "the break after an opening bracket",
        ),
        (
            format!("function {long}(a: Int) {{}}"),
            "the break after an opening bracket",
        ),
        (format!("if {long} {{"), "the break before a header's `{`"),
        (
            format!("}} else if {long} {{"),
            "the break before a header's `{`",
        ),
        (
            format!("for x in {long} {{"),
            "the break before a header's `{`",
        ),
        (format!("{long}, b,"), "the break after a comma"),
    ] {
        assert_eq!(unused_break(&stretch), Some(place), "{stretch}");
    }
    for stretch in [
        format!("let v: Map[Int, String] = \"{long}\";"),
        format!("var {long}: List[Int] = - 3;"),
        format!("E.B({long}, _) => {{"),
        format!("Some({long}) => {{"),
        format!("return {long}();"),
        format!("\"{long}\","),
        format!("if {long}"),
        format!("while {long}"),
        format!(") -> Result[{long}, IoError] {{"),
        format!("function {long}("),
        format!("inout {long}: List[Int],"),
        format!("{long}.x[i].y?;"),
        format!("not not {long}"),
        format!("== {long}"),
        format!("{long}("),
        format!("{long}: Map[Int, Int],"),
        format!("{long},"),
    ] {
        assert_eq!(unused_break(&stretch), None, "{stretch}");
    }
}

fn strict_programs(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).expect("a program folder lists") {
        let entry_path = entry.expect("a folder entry reads").path();
        if entry_path.is_dir() {
            strict_programs(&entry_path, out);
        } else if entry_path
            .extension()
            .is_some_and(|extension| extension == "papx")
        {
            out.push(entry_path);
        }
    }
}

fn assert_width_kept(text: &str) {
    for line in text.lines().filter(|line| line.chars().count() > WIDTH) {
        if let Some(place) = unused_break(line.trim_start()) {
            panic!("this line passes {WIDTH} columns with {place} left on it:\n{line}");
        }
    }
}

fn unused_break(stretch: &str) -> Option<&'static str> {
    let tokens: Vec<Tok> = lex(stretch)
        .unwrap_or_else(|error| panic!("a formatted line lexes: {error:?}: {stretch}"))
        .into_iter()
        .map(|token| token.tok)
        .filter(|tok| *tok != Tok::Eof)
        .collect();
    let body = match tokens.iter().position(|tok| *tok == Tok::FatArrow) {
        Some(arrow) => &tokens[arrow + 1..],
        None => &tokens[..],
    };
    let header = tokens
        .iter()
        .any(|tok| matches!(tok, Tok::If | Tok::While | Tok::For | Tok::Match));
    if header && tokens.last() == Some(&Tok::LBrace) {
        return Some("the break before a header's `{`");
    }
    let signature = tokens.first() == Some(&Tok::Function);
    let mut in_type_or_index = Vec::new();
    for (at, tok) in body.iter().enumerate() {
        let before = at.checked_sub(1).map(|at| &body[at]);
        let after = body.get(at + 1);
        let after_a_value = before.is_some_and(ends_value);
        match tok {
            _ if is_binary(tok) && after_a_value => {
                return Some("the break before an operator");
            }
            Tok::LParen if after_a_value && matches!(before, Some(Tok::Ident(_))) => {
                let empty = after == Some(&Tok::RParen);
                if after.is_some() && (!empty || signature) {
                    return Some("the break after an opening bracket");
                }
                in_type_or_index.push(false);
            }
            Tok::LBracket if after_a_value => in_type_or_index.push(true),
            Tok::LBracket if after.is_some_and(|next| *next != Tok::RBracket) => {
                return Some("the break after an opening bracket");
            }
            Tok::LBrace if after.is_some_and(|next| *next != Tok::RBrace) => {
                return Some("the break after an opening bracket");
            }
            Tok::LParen | Tok::LBracket | Tok::LBrace => in_type_or_index.push(false),
            Tok::RParen | Tok::RBracket | Tok::RBrace => {
                in_type_or_index.pop();
            }
            Tok::Comma if after.is_some() && in_type_or_index.last() != Some(&true) => {
                return Some("the break after a comma");
            }
            _ => {}
        }
    }
    None
}

fn ends_value(tok: &Tok) -> bool {
    matches!(
        tok,
        Tok::Ident(_)
            | Tok::Int(_)
            | Tok::Float(_)
            | Tok::Str(_)
            | Tok::True
            | Tok::False
            | Tok::RParen
            | Tok::RBracket
            | Tok::Question
    )
}

fn is_binary(tok: &Tok) -> bool {
    matches!(
        tok,
        Tok::Plus
            | Tok::Minus
            | Tok::Star
            | Tok::Slash
            | Tok::Percent
            | Tok::EqEq
            | Tok::NotEq
            | Tok::Lt
            | Tok::Le
            | Tok::Gt
            | Tok::Ge
            | Tok::And
            | Tok::Or
    )
}

#[test]
fn spans_of_lists_the_spans_in_the_order_respanned_visits_them() {
    let program = parse(EVERY_KIND_OF_NODE).expect("the source parses");
    let mut visited = Vec::new();
    let mut count: u32 = 0;
    let numbered = respanned(&program, |span| {
        visited.push(span);
        count += 1;
        Span {
            node: count,
            ..span
        }
    });
    assert!(visited.len() > 100);
    assert_eq!(spans_of(&program), visited);
    let nodes: Vec<u32> = spans_of(&numbered).iter().map(|span| span.node).collect();
    assert_eq!(nodes, (1..=count).collect::<Vec<u32>>());
}
