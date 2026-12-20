use std::panic::{AssertUnwindSafe, catch_unwind};

use pappaya_check::check;
use pappaya_interp::{Halt, MemoryHost, run_main};
use pappaya_syntax::parse;

const OPEN_VALUES: [&str; 3] = ["[][0]", "Err(\"e\")?", "None"];

const POSITIONS: [&str; 22] = [
    "let b: Bool = not {v};",
    "let n: Int = -{v};",
    "let b: Bool = {v} == 1;",
    "let b: Bool = 1 == {v};",
    "let b: Bool = {v} != 1;",
    "let b: Bool = 1 != {v};",
    "let n: Int = {v} + 1;",
    "let n: Int = 1 + {v};",
    "let b: Bool = {v} < 1;",
    "let b: Bool = true or {v};",
    "let n: Int = {v}?;",
    "for x in {v} { let i: Int = x; }",
    "match {v} { _ => {} }",
    "let n: Int = {v};",
    "let n: Int = takes({v});",
    "return {v};",
    "return Ok({v});",
    "let n: Int = not {v};",
    "let b: Bool = -{v};",
    "let x = {v}; let i: Int = x; let s: String = x;",
    "for x in [{v}] { let i: Int = x; let s: String = x; }",
    "match Some({v}) { Some(x) => { let i: Int = x; let s: String = x; } None => {} }",
];

const EXPECTED: &str = r#"
Result[Int, String] | let b: Bool = not [][0]; | aborted R0002
Result[Int, String] | let b: Bool = not Err("e")?; | ran to Err("e")
Result[Int, String] | let b: Bool = not None; | rejected E0100@23
Result[Int, String] | let n: Int = -[][0]; | aborted R0002
Result[Int, String] | let n: Int = -Err("e")?; | ran to Err("e")
Result[Int, String] | let n: Int = -None; | rejected E0100@19
Result[Int, String] | let b: Bool = [][0] == 1; | aborted R0002
Result[Int, String] | let b: Bool = Err("e")? == 1; | ran to Err("e")
Result[Int, String] | let b: Bool = None == 1; | rejected E0100@19
Result[Int, String] | let b: Bool = 1 == [][0]; | aborted R0002
Result[Int, String] | let b: Bool = 1 == Err("e")?; | ran to Err("e")
Result[Int, String] | let b: Bool = 1 == None; | rejected E0100@19
Result[Int, String] | let b: Bool = [][0] != 1; | aborted R0002
Result[Int, String] | let b: Bool = Err("e")? != 1; | ran to Err("e")
Result[Int, String] | let b: Bool = None != 1; | rejected E0100@19
Result[Int, String] | let b: Bool = 1 != [][0]; | aborted R0002
Result[Int, String] | let b: Bool = 1 != Err("e")?; | ran to Err("e")
Result[Int, String] | let b: Bool = 1 != None; | rejected E0100@19
Result[Int, String] | let n: Int = [][0] + 1; | aborted R0002
Result[Int, String] | let n: Int = Err("e")? + 1; | ran to Err("e")
Result[Int, String] | let n: Int = None + 1; | rejected E0100@18
Result[Int, String] | let n: Int = 1 + [][0]; | aborted R0002
Result[Int, String] | let n: Int = 1 + Err("e")?; | ran to Err("e")
Result[Int, String] | let n: Int = 1 + None; | rejected E0100@18
Result[Int, String] | let b: Bool = [][0] < 1; | aborted R0002
Result[Int, String] | let b: Bool = Err("e")? < 1; | ran to Err("e")
Result[Int, String] | let b: Bool = None < 1; | rejected E0100@19
Result[Int, String] | let b: Bool = true or [][0]; | ran to Ok(0)
Result[Int, String] | let b: Bool = true or Err("e")?; | ran to Ok(0)
Result[Int, String] | let b: Bool = true or None; | rejected E0100@27
Result[Int, String] | let n: Int = [][0]?; | aborted R0002
Result[Int, String] | let n: Int = Err("e")??; | ran to Err("e")
Result[Int, String] | let n: Int = None?; | rejected E0204@18
Result[Int, String] | for x in [][0] { let i: Int = x; } | rejected E0112@14
Result[Int, String] | for x in Err("e")? { let i: Int = x; } | rejected E0112@14
Result[Int, String] | for x in None { let i: Int = x; } | rejected E0112@14
Result[Int, String] | match [][0] { _ => {} } | rejected E0112@11
Result[Int, String] | match Err("e")? { _ => {} } | rejected E0112@11
Result[Int, String] | match None { _ => {} } | rejected E0112@11
Result[Int, String] | let n: Int = [][0]; | aborted R0002
Result[Int, String] | let n: Int = Err("e")?; | ran to Err("e")
Result[Int, String] | let n: Int = None; | rejected E0100@18
Result[Int, String] | let n: Int = takes([][0]); | aborted R0002
Result[Int, String] | let n: Int = takes(Err("e")?); | ran to Err("e")
Result[Int, String] | let n: Int = takes(None); | rejected E0100@24
Result[Int, String] | return [][0]; | aborted R0002
Result[Int, String] | return Err("e")?; | ran to Err("e")
Result[Int, String] | return None; | rejected E0100@12
Result[Int, String] | return Ok([][0]); | aborted R0002
Result[Int, String] | return Ok(Err("e")?); | ran to Err("e")
Result[Int, String] | return Ok(None); | rejected E0100@12
Result[Int, String] | let n: Int = not [][0]; | rejected E0100@18
Result[Int, String] | let n: Int = not Err("e")?; | rejected E0100@18
Result[Int, String] | let n: Int = not None; | rejected E0100@22
Result[Int, String] | let b: Bool = -[][0]; | rejected E0100@20
Result[Int, String] | let b: Bool = -Err("e")?; | rejected E0100@20
Result[Int, String] | let b: Bool = -None; | rejected E0100@20
Result[Int, String] | let x = [][0]; let i: Int = x; let s: String = x; | rejected E0112@13
Result[Int, String] | let x = Err("e")?; let i: Int = x; let s: String = x; | rejected E0112@13
Result[Int, String] | let x = None; let i: Int = x; let s: String = x; | rejected E0112@13
Result[Int, String] | for x in [[][0]] { let i: Int = x; let s: String = x; } | rejected E0112@14
Result[Int, String] | for x in [Err("e")?] { let i: Int = x; let s: String = x; } | rejected E0112@14
Result[Int, String] | for x in [None] { let i: Int = x; let s: String = x; } | rejected E0112@14
Result[Int, String] | match Some([][0]) { Some(x) => { let i: Int = x; let s: String = x; } None => {} } | rejected E0112@11
Result[Int, String] | match Some(Err("e")?) { Some(x) => { let i: Int = x; let s: String = x; } None => {} } | rejected E0112@11
Result[Int, String] | match Some(None) { Some(x) => { let i: Int = x; let s: String = x; } None => {} } | rejected E0112@11
Int | let b: Bool = not [][0]; | aborted R0002
Int | let b: Bool = not Err("e")?; | rejected E0204@23
Int | let b: Bool = not None; | rejected E0100@23
Int | let n: Int = -[][0]; | aborted R0002
Int | let n: Int = -Err("e")?; | rejected E0204@19
Int | let n: Int = -None; | rejected E0100@19
Int | let b: Bool = [][0] == 1; | aborted R0002
Int | let b: Bool = Err("e")? == 1; | rejected E0204@19
Int | let b: Bool = None == 1; | rejected E0100@19
Int | let b: Bool = 1 == [][0]; | aborted R0002
Int | let b: Bool = 1 == Err("e")?; | rejected E0204@24
Int | let b: Bool = 1 == None; | rejected E0100@19
Int | let b: Bool = [][0] != 1; | aborted R0002
Int | let b: Bool = Err("e")? != 1; | rejected E0204@19
Int | let b: Bool = None != 1; | rejected E0100@19
Int | let b: Bool = 1 != [][0]; | aborted R0002
Int | let b: Bool = 1 != Err("e")?; | rejected E0204@24
Int | let b: Bool = 1 != None; | rejected E0100@19
Int | let n: Int = [][0] + 1; | aborted R0002
Int | let n: Int = Err("e")? + 1; | rejected E0204@18
Int | let n: Int = None + 1; | rejected E0100@18
Int | let n: Int = 1 + [][0]; | aborted R0002
Int | let n: Int = 1 + Err("e")?; | rejected E0204@22
Int | let n: Int = 1 + None; | rejected E0100@18
Int | let b: Bool = [][0] < 1; | aborted R0002
Int | let b: Bool = Err("e")? < 1; | rejected E0204@19
Int | let b: Bool = None < 1; | rejected E0100@19
Int | let b: Bool = true or [][0]; | ran to 0
Int | let b: Bool = true or Err("e")?; | rejected E0204@27
Int | let b: Bool = true or None; | rejected E0100@27
Int | let n: Int = [][0]?; | rejected E0204@18
Int | let n: Int = Err("e")??; | rejected E0204@18 E0204@18
Int | let n: Int = None?; | rejected E0204@18
Int | for x in [][0] { let i: Int = x; } | rejected E0112@14
Int | for x in Err("e")? { let i: Int = x; } | rejected E0204@14
Int | for x in None { let i: Int = x; } | rejected E0112@14
Int | match [][0] { _ => {} } | rejected E0112@11
Int | match Err("e")? { _ => {} } | rejected E0204@11
Int | match None { _ => {} } | rejected E0112@11
Int | let n: Int = [][0]; | aborted R0002
Int | let n: Int = Err("e")?; | rejected E0204@18
Int | let n: Int = None; | rejected E0100@18
Int | let n: Int = takes([][0]); | aborted R0002
Int | let n: Int = takes(Err("e")?); | rejected E0204@24
Int | let n: Int = takes(None); | rejected E0100@24
Int | return [][0]; | aborted R0002
Int | return Err("e")?; | rejected E0204@12
Int | return None; | rejected E0100@12
Int | return Ok([][0]); | rejected E0100@12
Int | return Ok(Err("e")?); | rejected E0204@15
Int | return Ok(None); | rejected E0100@12
Int | let n: Int = not [][0]; | rejected E0100@18
Int | let n: Int = not Err("e")?; | rejected E0204@22
Int | let n: Int = not None; | rejected E0100@22
Int | let b: Bool = -[][0]; | rejected E0100@20
Int | let b: Bool = -Err("e")?; | rejected E0204@20
Int | let b: Bool = -None; | rejected E0100@20
Int | let x = [][0]; let i: Int = x; let s: String = x; | rejected E0112@13
Int | let x = Err("e")?; let i: Int = x; let s: String = x; | rejected E0204@13
Int | let x = None; let i: Int = x; let s: String = x; | rejected E0112@13
Int | for x in [[][0]] { let i: Int = x; let s: String = x; } | rejected E0112@14
Int | for x in [Err("e")?] { let i: Int = x; let s: String = x; } | rejected E0204@15
Int | for x in [None] { let i: Int = x; let s: String = x; } | rejected E0112@14
Int | match Some([][0]) { Some(x) => { let i: Int = x; let s: String = x; } None => {} } | rejected E0112@11
Int | match Some(Err("e")?) { Some(x) => { let i: Int = x; let s: String = x; } None => {} } | rejected E0204@16
Int | match Some(None) { Some(x) => { let i: Int = x; let s: String = x; } None => {} } | rejected E0112@11
"#;

const RETURNS: [&str; 2] = ["Result[Int, String]", "Int"];

fn outcome(main_returns: &str, position: &str, value: &str) -> String {
    let statement = position.replace("{v}", value);
    let ending = if main_returns == "Int" {
        "return 0;"
    } else {
        "return Ok(0);"
    };
    let source = format!(
        "function takes(n: Int) -> Int {{ return n; }}\nfunction main() -> {main_returns} {{\n    {statement}\n    {ending}\n}}"
    );
    let program = parse(&source).expect("each case parses");
    let resolved = match check(&program) {
        Ok(resolved) => resolved,
        Err(diagnostics) => {
            let codes: Vec<String> = diagnostics
                .iter()
                .map(|found| format!("{}@{}", found.code.id(), found.span.col))
                .collect();
            return format!("rejected {}", codes.join(" "));
        }
    };
    let ran = catch_unwind(AssertUnwindSafe(|| {
        run_main(&resolved, &mut MemoryHost::default())
    }));
    match ran {
        Ok(Ok(value)) => format!("ran to {value}"),
        Ok(Err(halt)) => format!("aborted {}", aborted(halt, &source)),
        Err(_) => panic!("a checked program panicked:\n{source}"),
    }
}

#[test]
fn an_open_value_in_every_position_is_refused_or_runs_as_the_type_it_was_given() {
    let mut table = Vec::new();
    for main_returns in RETURNS {
        for position in POSITIONS {
            for value in OPEN_VALUES {
                let statement = position.replace("{v}", value);
                table.push(format!(
                    "{main_returns} | {statement} | {}",
                    outcome(main_returns, position, value)
                ));
            }
        }
    }
    let expected: Vec<&str> = EXPECTED.trim().lines().collect();
    assert_eq!(table.len(), 132);
    for (found, wanted) in table.iter().zip(&expected) {
        assert_eq!(found, wanted);
    }
    assert_eq!(table.len(), expected.len());
}

fn codes(body: &str) -> Vec<&'static str> {
    let source = format!(
        "function takes(n: Int) -> Int {{ return n; }}\nfunction main() -> Result[Int, String] {{\n    {body}\n    return Ok(0);\n}}"
    );
    let program = parse(&source).expect("each case parses");
    let mut found: Vec<&'static str> = match check(&program) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.iter().map(|found| found.code.id()).collect(),
    };
    found.sort_unstable();
    found
}

const SHAPES: [&str; 12] = [
    "{v}",
    "not {v}",
    "-{v}",
    "{v} + {v}",
    "{v} * 1",
    "1 + {v}",
    "({v})[0]",
    "takes({v})",
    "{v}?",
    "[{v}][0]",
    "[1, {v}][0]",
    "Ok({v})?",
];

const ANNOTATIONS: [&str; 3] = [
    "let n: Int = {e};",
    "let b: Bool = ({e}) == 1;",
    "let b: Bool = 1 == ({e});",
];

#[test]
fn an_open_value_whose_type_is_written_is_never_cannot_infer() {
    let mut checked = 0;
    let mut cannot = Vec::new();
    for annotation in ANNOTATIONS {
        for shape in SHAPES {
            for value in OPEN_VALUES {
                let expression = shape.replace("{v}", value);
                let body = annotation.replace("{e}", &expression);
                if codes(&body).contains(&"E0112") {
                    cannot.push(body);
                }
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 108);
    assert!(cannot.is_empty(), "{}", cannot.join("\n"));
}

const POOL: [&str; 8] = [
    "nope",
    "1",
    "\"x\"",
    "Err(\"e\")?",
    "Ok(1)",
    "Ok(\"x\")",
    "[]",
    "None",
];

const SYMMETRIC: [(&str, &str); 5] = [
    ("==", "=="),
    ("!=", "!="),
    ("+", "+"),
    ("*", "*"),
    ("<", ">"),
];

fn adds_cannot_infer_to_another_error(found: &[&str]) -> bool {
    found.contains(&"E0112") && found.iter().any(|code| *code != "E0112")
}

#[test]
fn swapping_operands_or_list_items_never_changes_the_codes() {
    let mut differ = Vec::new();
    let mut added = Vec::new();
    let mut checked = 0;
    let mut texts = std::collections::HashSet::new();
    let mut runs = 0;
    let mut codes = |body: &str| {
        texts.insert(body.to_string());
        runs += 1;
        codes(body)
    };
    for left in POOL {
        for right in POOL {
            for (op, mirrored) in SYMMETRIC {
                let forward = format!("let r = {left} {op} {right};");
                let backward = format!("let r = {right} {mirrored} {left};");
                let (one, other) = (codes(&forward), codes(&backward));
                if one != other {
                    differ.push(format!("{forward} {one:?} | {backward} {other:?}"));
                }
                if adds_cannot_infer_to_another_error(&one) {
                    added.push(format!("{forward} {one:?}"));
                }
                checked += 1;
            }
            for third in POOL {
                let items = [left, right, third];
                let body = format!("let r = [{}];", items.join(", "));
                let first = codes(&body);
                for order in [[0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
                    let permuted: Vec<&str> = order.iter().map(|&at| items[at]).collect();
                    let other = format!("let r = [{}];", permuted.join(", "));
                    let found = codes(&other);
                    if found != first {
                        differ.push(format!("{body} {first:?} | {other} {found:?}"));
                    }
                }
                if adds_cannot_infer_to_another_error(&first) {
                    added.push(format!("{body} {first:?}"));
                }
                checked += 1;
            }
        }
        for wrapper in ["Ok", "Err", "Some"] {
            let alone = format!("let r = {wrapper}({left});");
            let listed = format!("let r = [{wrapper}({left})];");
            let (one, other) = (codes(&alone), codes(&listed));
            if one != other {
                differ.push(format!("{alone} {one:?} | {listed} {other:?}"));
            }
            for found in [&one, &other] {
                if adds_cannot_infer_to_another_error(found) {
                    added.push(format!("{alone} {found:?}"));
                }
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 64 * 5 + 512 + 8 * 3);
    assert_eq!((runs, texts.len()), (3_760, 944));
    assert!(
        differ.is_empty(),
        "{} differ:\n{}",
        differ.len(),
        differ.join("\n")
    );
    assert!(
        added.is_empty(),
        "{} add E0112:\n{}",
        added.len(),
        added.join("\n")
    );
}

fn ran(source: &str) -> String {
    let program = parse(source).expect("each program parses");
    let resolved = check(&program).unwrap_or_else(|found| panic!("{source}\nchecks: {found:?}"));
    match run_main(&resolved, &mut MemoryHost::default()) {
        Ok(value) => value.to_string(),
        Err(halt) => format!("aborted {}", aborted(halt, source)),
    }
}

fn aborted(halt: Halt, source: &str) -> &'static str {
    match halt {
        Halt::Abort(abort) => abort.code.id(),
        Halt::Malformed(problem) => panic!("a checked program was malformed: {problem}\n{source}"),
    }
}

#[test]
fn open_value_programs_run_to_their_values() {
    let take = "function take(sink n: Int) -> Int { return n; }\n";
    let read_then_given = format!(
        "{take}function main() -> Int {{ var x = 1; let v = x + take(sink x); return v; }}"
    );
    assert_eq!(ran(&read_then_given), "2");
    for comparison in ["get([-[][0]], 0) == w", "w == get([-[][0]], 0)"] {
        let source = format!(
            "function main() -> Bool {{ let w: Option[Int] = Some(1); return true or ({comparison}); }}"
        );
        assert_eq!(ran(&source), "true", "{comparison}");
    }
    assert_eq!(
        ran("function main() -> Result[Int, String] { return Ok([Ok(1)][0]?); }"),
        "Ok(1)"
    );
    assert_eq!(
        ran("function main() -> Result[Bool, String] { return Ok(Err(\"e\")? < 1); }"),
        "Err(\"e\")"
    );
    for comparison in ["Ok(-[][0])? == 1", "1 == Ok(-[][0])?"] {
        let source = format!(
            "function main() -> Result[Bool, String] {{ return Ok(true or ({comparison})); }}"
        );
        assert_eq!(ran(&source), "Ok(true)", "{comparison}");
    }
}
