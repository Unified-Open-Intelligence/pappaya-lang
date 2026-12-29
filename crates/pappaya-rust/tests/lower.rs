use pappaya_check::check;
use pappaya_rust::map::SourceMap;
use pappaya_rust::{Excerpt, ExcerptCluster, RustProgram, lower};
use pappaya_syntax::parse;

const PROGRAM: &str = "\
function type(n: Int) -> Int {
    return n * 2;
}

function main(out: Stdout) {
    let self_ = type(21);
    print(out, to_string(self_));
}
";

fn bracketed_and_two_wide_past_ascii(_: u32, line: &str) -> Excerpt {
    let shown = format!("[{line}]");
    let clusters = shown
        .chars()
        .zip(0..)
        .map(|(letter, at)| ExcerptCluster {
            at,
            chars: 1,
            width: if letter.is_ascii() { 1 } else { 2 },
        })
        .collect();
    Excerpt { shown, clusters }
}

fn lowered(source: &str) -> RustProgram {
    let tree = parse(source).expect("the program parses");
    let program = check(&tree).expect("the program checks");
    lower(
        &program,
        "doubled.papx",
        source,
        bracketed_and_two_wide_past_ascii,
    )
}

fn origin(program: &RustProgram, rust: &str) -> Option<(u32, u32)> {
    let position = program
        .rust
        .lines()
        .position(|line| line.trim() == rust || line.contains(rust))
        .unwrap_or_else(|| panic!("no Rust line holds {rust}:\n{}", program.rust));
    program
        .map
        .origin(u32::try_from(position + 1).expect("a small line number"))
        .map(|span| (span.line, span.col))
}

fn origin_line(program: &RustProgram, rust: &str) -> Option<u32> {
    origin(program, rust).map(|(line, _)| line)
}

#[test]
fn an_else_if_condition_maps_to_its_own_place() {
    let program = lowered(
        "function main(out: Stdout) {\n    let ready = true;\n    if false {\n        return;\n    } else if ready {\n        print(out, \"ready\");\n    }\n}\n",
    );
    assert_eq!(origin(&program, "} else if ready {"), Some((5, 15)));
}

#[test]
fn each_statement_maps_back_to_its_own_pappaya_line() {
    let program = lowered(PROGRAM);
    assert_eq!(origin_line(&program, "pub fn r#type("), Some(1));
    assert_eq!(origin_line(&program, "rt_::mul("), Some(2));
    assert_eq!(origin_line(&program, "pub fn main("), Some(5));
    assert_eq!(origin_line(&program, "let self__: i64 = "), Some(6));
    assert_eq!(origin_line(&program, "rt_::print_int("), Some(7));
    assert!(!program.rust.contains("rt_::to_string(self__, "));
    let printed = program
        .rust
        .lines()
        .find(|line| line.contains("rt_::print_int("))
        .unwrap();
    assert!(printed.contains("rt_::site(7, 16,"), "{printed}");
    assert!(printed.contains("rt_::site(7, 5,"), "{printed}");
}

#[test]
fn records_choices_and_a_bare_return_map_to_their_own_lines() {
    let program = lowered(
        "struct Pair { a: Int }\nenum Tone { Low, High }\n\nfunction main(out: Stdout) {\n    print(out, \"a\");\n    return;\n}\n",
    );
    assert_eq!(origin(&program, "pub struct Pair"), Some((1, 1)));
    assert_eq!(origin(&program, "pub enum Tone"), Some((2, 1)));
    assert_eq!(origin_line(&program, "rt_::print("), Some(5));
    assert_eq!(origin(&program, "return;"), Some((6, 5)));
    assert_eq!(SourceMap::parse(&program.map.render()), Some(program.map));
}

#[test]
fn the_generated_rust_carries_the_source_for_abort_messages() {
    let rust = lowered(PROGRAM).rust;
    assert!(rust.contains("path: \"doubled.papx\""), "{rust}");
    assert!(rust.contains(&format!("text: {PROGRAM:?}")), "{rust}");
    assert!(rust.contains("rt_::run("), "{rust}");
}

fn inferred_chain(links: usize) -> String {
    let lets: Vec<String> = (0..links)
        .map(|link| format!("    let v{} = Some(v{link});", link + 1))
        .collect();
    format!(
        "function main(out: Stdout) {{\n    let v0 = 1;\n{}\n    if v{links} == v{links} {{\n        print(out, \"same\");\n    }}\n}}\n",
        lets.join("\n")
    )
}

#[test]
fn the_recursion_limit_counts_the_widest_settled_type_and_no_implicit_choice() {
    let rust = lowered(&inferred_chain(200)).rust;
    assert_eq!(
        rust.lines().nth(1),
        Some("#![recursion_limit = \"530\"]"),
        "{}",
        rust.lines().nth(1).unwrap_or_default()
    );
}

#[test]
fn the_documented_map_is_the_map_of_its_fixture() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let guide = std::fs::read_to_string(root.join("docs/guide/13-building-and-running.md"))
        .expect("the build guide");
    let (_, table) = guide
        .split_once("| Source map line |\n|---|\n")
        .expect("a map in the guide");
    let documented = table
        .lines()
        .take_while(|line| !line.is_empty())
        .map(|line| {
            line.strip_prefix("| `")
                .and_then(|cell| cell.strip_suffix("` |"))
                .expect("a source map line")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let source =
        std::fs::read_to_string(root.join("examples/word-count.papx")).expect("the fixture");
    let tree = parse(&source).expect("the fixture parses");
    let program = check(&tree).expect("the fixture checks");
    let map = lower(
        &program,
        "examples/word-count.papx",
        &source,
        bracketed_and_two_wide_past_ascii,
    )
    .map;
    assert_eq!(format!("{documented}\n"), map.render());
}

#[test]
fn a_map_that_is_not_a_source_map_is_refused() {
    assert_eq!(SourceMap::parse("not a map\n"), None);
    for entry in [
        "3 x:1-2:3",
        "3 1:1-1:2 sentence 0",
        "3 1:1-1:2 sentence x",
        "3 - sentence 2",
    ] {
        assert_eq!(
            SourceMap::parse(&format!("pappaya source map 1\nsource a.papx\n{entry}\n")),
            None,
            "{entry}"
        );
    }
}

#[test]
fn a_source_path_with_a_newline_or_backslash_survives_the_map() {
    let map = SourceMap {
        source: "odd\nname\\with\rmarks.papx".into(),
        lines: lowered(PROGRAM).map.lines,
        sentences: None,
    };
    assert_eq!(map.render().lines().count(), map.lines.len() + 2);
    assert_eq!(SourceMap::parse(&map.render()), Some(map));
}

const MOVES: &str = "\
struct Pair { left: List[Int], right: List[Int] }
enum L { Nil, Cons(Int, L) }
function add(sink xs: List[Int], v: Int) -> List[Int] {
    push(inout xs, v);
    return xs;
}
function cons(i: Int, sink l: L) -> L {
    return L.Cons(i, l);
}
function kept(xs: List[Int]) -> List[Int] {
    return xs;
}
function twice(sink xs: List[Int]) -> Pair {
    let first = xs;
    return Pair { left: first, right: xs };
}
function both(sink xs: List[Int]) -> Pair {
    return Pair { left: xs, right: xs };
}
function main(out: Stdout) {
    var xs = [0];
    var i = 0;
    while i < 3 {
        xs = add(sink xs, i);
        i = i + 1;
    }
    var l = L.Nil;
    for n in xs {
        l = cons(n, sink l);
    }
    print(out, to_string(len(both(sink kept(xs)).left)));
    match l {
        L.Cons(head, rest) => { print(out, to_string(head)); }
        L.Nil => {}
    }
}
";

#[test]
fn a_binding_is_moved_at_its_last_use_and_cloned_while_still_needed() {
    let rust = lowered(MOVES).rust;
    for moved in [
        "    return xs;",
        "    return L::Cons(i, ::std::boxed::Box::new(l));",
        "    return Pair { left: first, right: xs };",
        "        xs = crate::add(xs, i, ",
        "        l = crate::cons(n, l, ",
        "    match l {",
    ] {
        assert!(
            rust.lines().any(|line| line.starts_with(moved)),
            "no line starts {moved:?}:\n{rust}"
        );
    }
    for cloned in [
        "    return (*xs).clone();",
        "    let first: rt_::List<i64> = xs.clone();",
        "    return Pair { left: xs.clone(), right: xs.clone() };",
        "    for n in xs.clone() {",
    ] {
        assert!(
            rust.lines().any(|line| line == cloned),
            "no line is {cloned:?}:\n{rust}"
        );
    }
    assert_eq!(rust.matches(".clone()").count(), 5, "{rust}");
}

fn nested_loops(depth: usize) -> String {
    let mut source = String::from(
        "function keep(sink xs: List[Int]) -> Int {\n    return len(xs);\n}\n\nfunction main() -> Int {\n    var xs = [1];\n    var total = 0;\n",
    );
    for level in 0..depth {
        source.push_str(&format!("for n{level} in [0] {{\n"));
    }
    source.push_str("let zs = xs;\ntotal = total + keep(sink zs);\n");
    for level in 0..depth {
        source.push_str(&format!("total = total + n{level};\n"));
    }
    source.push_str(&"}\n".repeat(depth));
    source.push_str("    return total + keep(sink xs);\n}\n");
    source
}

#[test]
fn forty_nested_loops_clone_the_copy_inside_them_and_move_both_sunk_values() {
    let rust = lowered(&nested_loops(40)).rust;
    for wanted in [
        "let zs: rt_::List<i64> = xs.clone();",
        "crate::keep(zs, ",
        "    return rt_::add(total, crate::keep(xs, ",
    ] {
        assert_eq!(rust.matches(wanted).count(), 1, "{wanted:?} once:\n{rust}");
    }
}

#[test]
fn a_line_that_is_not_plain_ascii_carries_its_shown_text_and_only_its_clusters_that_are_not_one_letter_wide()
 {
    let rust =
        lowered("function main() -> Int {\n    let s = \"\u{65e5}\";\n    return len(s);\n}\n")
            .rust;
    let table = &rust[rust.find("lines: &[").expect("a line table")..];
    assert!(table.contains("number: 2,"), "{rust}");
    assert!(
        table.contains("shown: \"[    let s = \\\"\u{65e5}\\\";]\","),
        "{rust}"
    );
    assert!(table.contains("clusters: &[(14, 1, 2)],"), "{rust}");
    assert_eq!(table.matches("rt_::Line {").count(), 1, "{rust}");
}
