use pappaya_check::check;
use pappaya_check::resolved::{Handle, IoFailure, Program};
use pappaya_interp::{
    Abort, BYTES_PER_STEP, Halt, Host, MAX_CALL_DEPTH, MemoryHost, RenameFailure, Stopped, Stream,
    Undelivered, Value, run_main, run_main_limited, run_program,
};
use pappaya_syntax::parse;

fn checked(src: &str) -> Program {
    let program = parse(src).expect("test program parses");
    check(&program).unwrap_or_else(|diagnostics| {
        let problems: Vec<_> = diagnostics
            .into_iter()
            .map(|d| (d.code.id(), d.message))
            .collect();
        panic!("test program must pass the checker: {problems:?}")
    })
}

fn aborted(halt: Halt) -> Abort {
    match halt {
        Halt::Abort(abort) => abort,
        Halt::Malformed(problem) => panic!("a checked program was refused: {problem}"),
    }
}

fn value(src: &str) -> Value {
    run_main(&checked(src), &mut MemoryHost::default())
        .map_err(aborted)
        .unwrap_or_else(|abort| panic!("aborted with {}: {}", abort.code, abort.message()))
}

fn run(src: &str) -> String {
    value(src).to_string()
}

fn returns(result_type: &str, body: &str) -> String {
    run(&format!("function main() -> {result_type} {{ {body} }}"))
}

fn abort(src: &str) -> &'static str {
    match run_main(&checked(src), &mut MemoryHost::default()) {
        Ok(value) => panic!("expected an abort, got {value}"),
        Err(halt) => aborted(halt).code.id(),
    }
}

fn aborts(result_type: &str, body: &str) -> &'static str {
    abort(&format!("function main() -> {result_type} {{ {body} }}"))
}

#[test]
fn options_and_results_are_values_of_their_own() {
    assert_eq!(
        value("function main() -> Option[Int] { return Some(3); }"),
        Value::Option(Some(Box::new(Value::Int(3))))
    );
    assert_eq!(
        value("function main() -> Option[Int] { return None; }"),
        Value::Option(None)
    );
    assert_eq!(
        value("function main() -> Result[Int, String] { return Err(\"no\"); }"),
        Value::Result(Err(Box::new(Value::Str("no".into()))))
    );
    assert_eq!(
        value("function main() -> Result[Int, String] { return Ok(1); }"),
        Value::Result(Ok(Box::new(Value::Int(1))))
    );
}

#[test]
fn constants_of_every_literal_kind_run() {
    let src = "let COUNT = 2;\nlet RATE = 1.5;\nlet ON = true;\nlet NAME = \"pa\";
               function main() -> List[String] {
                   var out: List[String] = [];
                   if ON and RATE > 1.0 { push(inout out, NAME); }
                   push(inout out, to_string(COUNT));
                   return out;
               }";
    assert_eq!(run(src), r#"["pa", "2"]"#);
}

#[test]
fn a_record_literal_runs_its_fields_in_source_order() {
    let src = "struct Pair { first: Int, second: Int }
               function tick(inout n: Int) -> Int { n = n + 1; return n; }
               function main() -> Pair {
                   var n = 0;
                   return Pair { second: tick(inout n), first: tick(inout n) };
               }";
    assert_eq!(run(src), "Pair { first: 2, second: 1 }");
}

#[test]
fn a_float_comparison_with_nan_is_false() {
    assert_eq!(
        returns(
            "List[Bool]",
            "let z = 0.0; let nan = z / z; return [nan < 1.0, nan >= 1.0, nan == nan, nan != nan];"
        ),
        "[false, false, false, true]"
    );
}

#[test]
fn a_match_binds_a_choice_s_values_by_position() {
    let src = "enum Shape { Rect(Int, Int), Dot }
               function area(shape: Shape) -> Int {
                   match shape {
                       Shape.Rect(w, _) => { return w; }
                       Shape.Dot => { return 0; }
                   }
               }
               function main() -> List[Int] { return [area(Shape.Rect(3, 4)), area(Shape.Dot)]; }";
    assert_eq!(run(src), "[3, 0]");
}

#[test]
fn countdown() {
    let src = r#"
let LIMIT = 3;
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
function main() -> List[String] { return countdown(5); }
"#;
    assert_eq!(run(src), r#"["3", "even 2", "one"]"#);
}

#[test]
fn overflow_r0001() {
    assert_eq!(
        aborts("Int", "let x = 9223372036854775807; return x + 1;"),
        "R0001"
    );
    assert_eq!(
        aborts("Int", "let m = -9223372036854775808; return -m;"),
        "R0001"
    );
    assert_eq!(
        aborts("Int", "let m = -9223372036854775808; return m / -1;"),
        "R0001"
    );
    assert_eq!(aborts("Int", "return abs(-9223372036854775808);"), "R0001");
    assert_eq!(
        aborts("Int", "let x = 4611686018427387904; return x * 2;"),
        "R0001"
    );
    assert_eq!(
        returns("Int", "let m = -9223372036854775808; return m % -1;"),
        "0"
    );
}

#[test]
fn index_r0002() {
    assert_eq!(aborts("Int", "let xs = [1]; return xs[1];"), "R0002");
    assert_eq!(aborts("Int", "let xs = [1]; return xs[-1];"), "R0002");
    assert_eq!(aborts("Unit", "var xs = [1]; xs[3] = 2;"), "R0002");
}

#[test]
fn div_zero_r0003() {
    assert_eq!(aborts("Int", "let z = 0; return 1 / z;"), "R0003");
    assert_eq!(aborts("Int", "let z = 0; return 1 % z;"), "R0003");
    assert_eq!(returns("Float", "let z = 0.0; return 1.0 / z;"), "inf");
}

#[test]
fn deep_recursion_r0004() {
    let src = "function down(n: Int) -> Int { if n == 0 { return 0; } return down(n - 1) + 1; }
               function main() -> Int { return down(100000); }";
    assert_eq!(MAX_CALL_DEPTH, 10_000);
    assert_eq!(abort(src), "R0004");
    let priced_at_the_limit = "function down(n: Int) -> List[String] {
                   if n == 0 { return chars(\"blue green yellow orange purple\"); }
                   return down(n - 1);
               }
               function main() -> List[String] { return down(9998); }";
    for steps in [29_999, 30_000] {
        match limited(priced_at_the_limit, steps) {
            Err(Stopped::Halt(Halt::Abort(abort))) => {
                assert_eq!(abort.code.id(), "R0004", "{steps}")
            }
            other => panic!("expected R0004 on {steps} steps, got {other:?}"),
        }
    }
}

#[test]
fn recursion_under_the_limit_runs() {
    let src = "function down(n: Int) -> Int { if n == 0 { return 0; } return down(n - 1) + 1; }
               function main() -> Int { return down(9000); }";
    assert_eq!(run(src), "9000");
}

#[test]
fn recursion_to_the_limit_runs() {
    let src = "enum Step { More(Int), Done }
               function down(n: Int) -> Int {
                   let step = if_more(n);
                   match step {
                       Step.More(m) => {
                           if m > 0 { return 1 + clamp(down(m - 1), 0, m); }
                           return 0;
                       }
                       Step.Done => { return 0; }
                   }
               }
               function if_more(n: Int) -> Step { if n > 0 { return Step.More(n); } return Step.Done; }
               function main() -> Int { return down(DEEPEST); }";
    let deepest = MAX_CALL_DEPTH - 3;
    let src = src.replace("DEEPEST", &deepest.to_string());
    assert_eq!(run(&src), deepest.to_string());
}

#[test]
fn unicode_len_and_substring() {
    assert_eq!(returns("Int", "return len(\"héllo\");"), "5");
    assert_eq!(
        returns("String", "return substring(\"héllo\", 1, 3);"),
        "\"él\""
    );
    assert_eq!(
        returns("List[String]", "return chars(\"hé\");"),
        "[\"h\", \"é\"]"
    );
}

#[test]
fn substring_out_of_range_r0002() {
    assert_eq!(
        aborts("String", "return substring(\"abc\", 2, 1);"),
        "R0002"
    );
    assert_eq!(
        aborts("String", "return substring(\"abc\", 0, 4);"),
        "R0002"
    );
    assert_eq!(
        aborts("String", "return substring(\"abc\", -1, 1);"),
        "R0002"
    );
}

#[test]
fn nested_copy() {
    assert_eq!(
        returns(
            "List[List[Int]]",
            "var a = [[1]]; var b = a; b[0][0] = 9; return a;"
        ),
        "[[1]]"
    );
    let src = "function change(sink xs: List[Int]) -> List[Int] { xs[0] = 5; return xs; }
               function main() -> List[Int] { var a = [1]; var b = a; let c = change(sink b); return a; }";
    assert_eq!(run(src), "[1]");
}

#[test]
fn inout_writes_back() {
    assert_eq!(
        returns(
            "List[Int]",
            "var xs: List[Int] = []; push(inout xs, 1); return xs;"
        ),
        "[1]"
    );
    let src = "function bump(inout n: Int) { n = n + 1; }
               function main() -> List[Int] { var p = [1, 2]; bump(inout p[1]); bump(inout p[1]); return p; }";
    assert_eq!(run(src), "[1, 4]");
    let src = "struct Box { n: Int }
               function bump(inout n: Int) -> Int { n = n + 1; return n; }
               function main() -> List[Int] { var b = Box { n: 1 }; let r = bump(inout b.n); return [r, b.n]; }";
    assert_eq!(run(src), "[2, 2]");
}

#[test]
fn record_and_variant_display() {
    let types = "struct Item { name: String, count: Int } enum Reply { Spoken(String), Silent }";
    let item =
        format!("{types} function main() -> Item {{ return Item {{ count: 1, name: \"a\" }}; }}");
    assert_eq!(run(&item), "Item { name: \"a\", count: 1 }");
    let spoken = format!(
        "{types} function main() -> List[Reply] {{ return [Reply.Spoken(\"hi\"), Reply.Silent]; }}"
    );
    assert_eq!(run(&spoken), "[Reply.Spoken(\"hi\"), Reply.Silent]");
    assert_eq!(
        returns(
            "List[Option[Int]]",
            "let none: Option[Int] = None; return [Some(3), none];"
        ),
        "[Some(3), None]"
    );
    assert_eq!(run("function main() { }"), "()");
}

#[test]
fn float_display() {
    assert_eq!(returns("Float", "return 1.0;"), "1.0");
    assert_eq!(returns("Float", "return 0.1 + 0.2;"), "0.30000000000000004");
    assert_eq!(returns("Float", "let z = 0.0; return -1.0 / z;"), "-inf");
}

#[test]
fn string_escape_display() {
    assert_eq!(returns("String", "return \"a\\nb\";"), "\"a\\nb\"");
    assert_eq!(
        returns("String", "return \"say \\\"hi\\\"\\t\\\\\";"),
        "\"say \\\"hi\\\"\\t\\\\\""
    );
}

#[test]
fn match_runs_the_first_fitting_case() {
    let src = r#"
enum Reply { Spoken(String), Silent }
function describe(reply: Reply) -> String {
    match reply {
        Reply.Spoken(text) => { return "said: " + text; }
        Reply.Silent => { return "nothing"; }
    }
}
function size(n: Int) -> String {
    match n {
        0 => { return "zero"; }
        _ => { return "some"; }
    }
}
function main() -> List[String] {
    return [describe(Reply.Spoken("hi")), describe(Reply.Silent), size(0), size(7)];
}
"#;
    assert_eq!(run(src), r#"["said: hi", "nothing", "zero", "some"]"#);
}

#[test]
fn loops_and_records() {
    let src = r#"
struct Item { name: String, count: Int }
function total(items: List[Item]) -> Int {
    var running = 0;
    for item in items { running = running + item.count; }
    return running;
}
function main() -> Int {
    var items = [Item { name: "a", count: 2 }, Item { name: "b", count: 3 }];
    items[1].count = 10;
    return total(items);
}
"#;
    assert_eq!(run(src), "12");
}

#[test]
fn text_builtins() {
    assert_eq!(
        returns("List[String]", "return split(\"a,b,,c\", \",\");"),
        r#"["a", "b", "", "c"]"#
    );
    assert_eq!(
        returns("List[String]", "return split(\"ab\", \"\");"),
        r#"["a", "b"]"#
    );
    assert_eq!(
        returns("List[String]", "return split_words(\"  a \\t b \");"),
        r#"["a", "b"]"#
    );
    assert_eq!(
        returns("String", "return join([\"a\", \"b\"], \"-\");"),
        r#""a-b""#
    );
    assert_eq!(
        returns("String", "return to_lower(trim(\"  HeLLo \"));"),
        r#""hello""#
    );
    assert_eq!(
        returns(
            "List[Bool]",
            "return [contains(\"abc\", \"bc\"), starts_with(\"abc\", \"b\"), is_digit(\"7\"), is_digit(\"77\"), \"a\" < \"b\"];"
        ),
        "[true, false, true, false, true]"
    );
}

#[test]
fn number_builtins() {
    assert_eq!(
        returns(
            "List[Option[Int]]",
            "return [parse_int(\"-12\"), parse_int(\"+1\"), parse_int(\"x\"), parse_int(\"99999999999999999999\"), parse_int(\"\")];"
        ),
        "[Some(-12), None, None, None, None]"
    );
    assert_eq!(
        returns(
            "List[Option[Int]]",
            "return [checked_add(9223372036854775807, 1), checked_sub(1, 2), checked_mul(3, 4), get([7], 0), get([7], 1), get([7], -1)];"
        ),
        "[None, Some(-1), Some(12), Some(7), None, None]"
    );
    assert_eq!(
        returns(
            "List[Int]",
            "return [min(1, 2), max(1, 2), abs(-3), clamp(5, 0, 3), clamp(-5, 0, 3)];"
        ),
        "[1, 2, 3, 3, 0]"
    );
    assert_eq!(returns("String", "return to_string(-42);"), r#""-42""#);
}

#[test]
fn built_in_calls_count_toward_the_call_limit() {
    let down = "function down(n: Int) -> Int { if n == 0 { return abs(0); } return down(n - 1); }";
    let deepest = MAX_CALL_DEPTH - 3;
    assert_eq!(
        run(&format!(
            "{down}\nfunction main() -> Int {{ return down({deepest}); }}"
        )),
        "0"
    );
    assert_eq!(
        abort(&format!(
            "{down}\nfunction main() -> Int {{ return down({}); }}",
            deepest + 1
        )),
        "R0004"
    );
}

#[test]
fn deep_bodies_run_to_the_call_limit() {
    let nested = format!("{}f(n - 1){}", "(0 + ".repeat(40), ")".repeat(40));
    let src = format!(
        "function f(n: Int) -> Int {{ if n == 0 {{ return 0; }} return {nested}; }}\nfunction main() -> Int {{ return f(9990); }}"
    );
    assert_eq!(run(&src), "0");
}

#[test]
fn deep_values_print_and_drop() {
    let src = "enum Chain { End, Link(Int, Chain) }
               function build(n: Int) -> Chain { if n == 0 { return Chain.End; } return Chain.Link(n, build(n - 1)); }
               function main() -> Chain { return build(9000); }";
    let printed = std::thread::spawn(move || run(src))
        .join()
        .expect("runs on a small stack");
    assert!(
        printed.starts_with("Chain.Link(9000, Chain.Link(8999, "),
        "{}",
        &printed[..60]
    );
}

#[test]
fn list_builtins() {
    assert_eq!(
        returns(
            "List[Int]",
            "var xs = [5, 6, 7];\n    push(inout xs, 8);\n    let none: List[Int] = [];\n    return [len(xs), len(none), len(chars(\"ab\"))];"
        ),
        "[4, 0, 2]"
    );
    assert_eq!(
        returns(
            "List[Option[Int]]",
            "return [get([5], 0), get([5], 1), get([5], -1)];"
        ),
        "[Some(5), None, None]"
    );
}

#[test]
fn read_line_drops_only_a_line_ending() {
    let program = checked(
        "function main(input: Stdin) -> Result[List[Int], IoError] {
            var lengths: List[Int] = [];
            var reading = true;
            while reading {
                match read_line(input)? {
                    Some(line) => { push(inout lengths, len(line)); }
                    None => { reading = false; }
                }
            }
            return Ok(lengths);
        }",
    );
    let mut host = MemoryHost {
        input: "ab\r\nc\r\r\n\nd\r".to_string(),
        ..MemoryHost::default()
    };
    let lengths = run_main(&program, &mut host).expect("runs");
    assert_eq!(lengths.to_string(), "Ok([2, 2, 0, 2])");
}

#[test]
fn pending_output_is_delivered_before_a_limited_run_stops() {
    use std::cell::RefCell;
    use std::io;
    use std::rc::Rc;

    struct Capture(Rc<RefCell<Vec<u8>>>);

    impl io::Write for Capture {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let program = checked(r#"function main(out: Stdout) { print(out, "ready"); while true {} }"#);
    let captured = Rc::new(RefCell::new(Vec::new()));
    let mut host = pappaya_interp::SystemHost::with_streams(
        vec![],
        io::empty(),
        Capture(captured.clone()),
        io::sink(),
    );
    for repeat in 1..=2 {
        assert_eq!(
            run_main_limited(&program, &mut host, 40),
            Err(Stopped::OutOfSteps)
        );
        assert_eq!(*captured.borrow(), b"ready\n".repeat(repeat));
    }
}

#[test]
fn an_undelivered_write_names_its_stream_in_the_abort() {
    let refused = |src: &str, closed: Stream| {
        let mut host = MemoryHost {
            closed: Some(closed),
            ..MemoryHost::default()
        };
        let abort = aborted(run_program(&checked(src), &mut host).expect_err("aborts"));
        (abort.code.id(), abort.message())
    };
    assert_eq!(
        refused(
            "function main(err: Stderr) { write(err, \"x\"); }",
            Stream::Stderr
        ),
        ("R0005", "standard error could not be written".to_string())
    );
    assert_eq!(
        refused(
            "function main() -> Result[Unit, String] { return Err(\"x\"); }",
            Stream::Stderr
        ),
        (
            "R0005",
            "the result of `main` could not be written".to_string()
        )
    );
    assert_eq!(
        refused("function main() -> Int { return 7; }", Stream::Stdout),
        (
            "R0005",
            "the result of `main` could not be written".to_string()
        )
    );
}

fn limited(src: &str, steps: u64) -> Result<Value, Stopped> {
    run_main_limited(&checked(src), &mut MemoryHost::default(), steps)
}

fn limited_output(src: &str, steps: u64) -> (Result<Value, Stopped>, String) {
    let mut host = MemoryHost::default();
    let outcome = run_main_limited(&checked(src), &mut host, steps);
    (outcome, host.stdout)
}

fn cheapest_budget(src: &str) -> u64 {
    let enough = (0..=20)
        .map(|power| 1u64 << power)
        .find(|&steps| limited(src, steps) != Err(Stopped::OutOfSteps))
        .expect("the program ends within a million steps");
    let (mut low, mut high) = (0, enough);
    while low + 1 < high {
        let middle = (low + high) / 2;
        if limited(src, middle) == Err(Stopped::OutOfSteps) {
            low = middle;
        } else {
            high = middle;
        }
    }
    assert_eq!(limited(src, high - 1), Err(Stopped::OutOfSteps), "{src}");
    assert!(
        limited(src, high).is_ok(),
        "{src} ends without a value on {high} steps"
    );
    high
}

#[test]
#[should_panic(expected = "ends without a value on 2 steps")]
fn the_cheapest_budget_refuses_a_program_that_aborts() {
    cheapest_budget("function main() -> Int { return 1 / 0; }");
}

#[test]
fn a_step_budget_stops_loops_that_never_end() {
    for endless in [
        "function main() { while true {} }",
        "function main() { var n = 0; while true { n = n + 1; } }",
        "function main() { var xs = [1]; for x in xs { while true {} } }",
        "function f(n: Int) -> Int { return f(n - 1) + 1; }\nfunction main() -> Int { return f(30); }",
    ] {
        assert_eq!(
            limited(endless, 10_000),
            Err(Stopped::OutOfSteps),
            "{endless}"
        );
    }
}

#[test]
fn branching_recursion_is_stopped_long_before_the_call_limit() {
    let branching = "function f(n: Int) -> Int { if n == 0 { return 1; } return f(n - 1) + f(n - 1); }\nfunction main() -> Int { return f(N); }";
    assert_eq!(
        limited(&branching.replace('N', "8"), 10_000),
        Ok(Value::Int(256))
    );
    assert_eq!(
        limited(&branching.replace('N', "20"), 10_000),
        Err(Stopped::OutOfSteps)
    );
}

#[test]
fn each_statement_loop_turn_and_call_costs_one_step() {
    let counting = "function main() -> Int { var n = 0; while n < 100 { n = n + 1; } return n; }";
    assert_eq!(cheapest_budget(counting), 204);
    assert_eq!(limited(counting, 204), Ok(Value::Int(100)));
    for (src, steps) in [
        ("function main() {}", 1),
        ("function main() { while false {} }", 2),
        ("function main() { for x in [1, 2] {} }", 4),
        ("function main() -> Int { return len([1]); }", 2),
        (
            "function one() -> Int { return 1; }\nfunction main() -> Int { return one(); }",
            4,
        ),
    ] {
        assert_eq!(cheapest_budget(src), steps, "{src}");
    }
    assert_eq!(limited("function main() {}", 0), Err(Stopped::OutOfSteps));
}

#[test]
fn a_loop_pays_for_its_turn_before_its_body_runs() {
    for (src, steps) in [
        (
            "function main() -> Int { while true { return 7; } return 0; }",
            4,
        ),
        (
            "function main() -> Int { for x in [7, 8] { return x; } return 0; }",
            4,
        ),
    ] {
        assert_eq!(limited(src, steps - 1), Err(Stopped::OutOfSteps), "{src}");
        assert_eq!(limited(src, steps), Ok(Value::Int(7)), "{src}");
    }
    let writes = "function main(out: Stdout) -> Int { while true { print(out, \"x\"); return 1; } return 0; }";
    assert_eq!(
        limited_output(writes, 3),
        (Err(Stopped::OutOfSteps), String::new())
    );
    assert_eq!(
        limited_output(writes, 5),
        (Ok(Value::Int(1)), "x\n".to_string())
    );
}

#[test]
fn values_that_grow_spend_steps_by_their_size() {
    let doubling = "function main() { var s = \"x\"; while true { s = s + s; } }";
    assert_eq!(limited(doubling, 10_000), Err(Stopped::OutOfSteps));
    let tree = "struct T { kids: List[T] }\nfunction main() { var t = T { kids: [] }; while true { t = T { kids: [t, t] }; } }";
    assert_eq!(limited(tree, 10_000), Err(Stopped::OutOfSteps));
    let printing = "function main(out: Stdout) { var s = \"x\"; var i = 0; while i < 20 { s = s + s; i = i + 1; } while true { print(out, s); } }";
    let (outcome, printed) = limited_output(printing, 10_000);
    assert_eq!(outcome, Err(Stopped::OutOfSteps));
    assert!(
        printed.len() < 10_000 * pappaya_interp::BYTES_PER_STEP,
        "{}",
        printed.len()
    );
    let small = "function main() -> Int { var s = \"x\"; var i = 0; while i < 5 { s = s + s; i = i + 1; } return len(s); }";
    assert_eq!(limited(small, 1_000), Ok(Value::Int(32)));
}

#[test]
fn only_reads_joins_and_built_in_results_spend_steps_by_size() {
    let big = "a".repeat(2048);
    for (src, steps) in [
        (
            format!("function main() -> Int {{ let s = \"{big}\"; return 0; }}"),
            3,
        ),
        (
            format!("function main() -> Int {{ let s = \"{big}\"; let t = s; return 0; }}"),
            6,
        ),
        (
            format!(
                "function main() -> Int {{ let xs = [\"{big}\", \"{big}\"]; let o = Some(\"{big}\"); return 0; }}"
            ),
            4,
        ),
        (
            format!(
                "function main() -> Int {{ let o = Some(\"{big}\"); match o {{ Some(x) => {{ return 1; }} None => {{ return 0; }} }} return 2; }}"
            ),
            6,
        ),
        (
            format!("function main() -> Int {{ let s = \"{big}\" + \"{big}\"; return 0; }}"),
            7,
        ),
        (
            format!("function main() -> Int {{ let n = len(to_lower(\"{big}\")); return n; }}"),
            5,
        ),
    ] {
        assert_eq!(cheapest_budget(&src), steps, "{src}");
    }
    let payload_of_one_step = BYTES_PER_STEP - size_of::<Value>();
    let length_of = |payload: usize| {
        format!(
            "function main() -> Int {{ return len(\"{}\" + \"\"); }}",
            "a".repeat(payload)
        )
    };
    let under = length_of(payload_of_one_step - 1);
    let exactly = length_of(payload_of_one_step);
    let as_int = |payload: usize| Value::Int(i64::try_from(payload).expect("a short text"));
    assert_eq!(limited(&under, 2), Ok(as_int(payload_of_one_step - 1)));
    assert_eq!(limited(&exactly, 2), Err(Stopped::OutOfSteps));
    assert_eq!(limited(&exactly, 3), Ok(as_int(payload_of_one_step)));
    let halves = |payload: usize| {
        format!(
            "function main() -> Int {{ let s = \"{}\" + \"{}\"; return 0; }}",
            "a".repeat(payload / 2),
            "a".repeat(payload - payload / 2)
        )
    };
    let exactly = halves(payload_of_one_step);
    assert_eq!(limited(&exactly, 3), Err(Stopped::OutOfSteps));
    assert_eq!(limited(&exactly, 4), Ok(Value::Int(0)));
    assert_eq!(
        limited(&halves(payload_of_one_step - 1), 3),
        Ok(Value::Int(0))
    );
    let takes_arguments = "function main(args: List[String]) -> Int { return 0; }";
    let mut host = MemoryHost {
        arguments: vec![big.clone(), big],
        ..MemoryHost::default()
    };
    assert_eq!(
        run_main_limited(&checked(takes_arguments), &mut host, 2),
        Ok(Value::Int(0))
    );
}

#[test]
fn a_built_in_pays_the_exact_weight_of_what_it_makes() {
    let spaces = " ".repeat(2048);
    let letters = "a".repeat(2048);
    for src in [
        format!("function main() -> Int {{ return len(trim(\"{spaces}\")); }}"),
        format!("function main() -> Int {{ return len(substring(\"{letters}\", 0, 0)); }}"),
        format!("function main() -> Int {{ return len(split_words(\"{spaces}\")); }}"),
        format!(
            "function main() -> Int {{ return len(trim(\"{}\")); }}",
            " ".repeat(BYTES_PER_STEP - size_of::<Value>())
        ),
    ] {
        assert_eq!(limited(&src, 1), Err(Stopped::OutOfSteps), "{src}");
        assert_eq!(limited(&src, 2), Ok(Value::Int(0)), "{src}");
    }
    let backwards =
        format!("function main() -> String {{ return substring(\"{letters}\", 5, 1); }}");
    match limited(&backwards, 2) {
        Err(Stopped::Halt(Halt::Abort(abort))) => assert_eq!(abort.code.id(), "R0002"),
        other => panic!("expected R0002, got {other:?}"),
    }
}

#[derive(Default)]
struct Writable {
    host: MemoryHost,
    writes: usize,
}

impl Host for Writable {
    fn arguments(&self) -> Vec<String> {
        self.host.arguments()
    }

    fn read_line(&mut self, input: Handle) -> Result<Option<String>, IoFailure> {
        self.host.read_line(input)
    }

    fn read_all(&mut self, input: Handle) -> Result<String, IoFailure> {
        self.host.read_all(input)
    }

    fn write(&mut self, stream: Stream, text: &str) -> Result<(), Undelivered> {
        self.host.write(stream, text)
    }

    fn read_file(&mut self, fs: Handle, path: &str) -> Result<String, IoFailure> {
        self.host.read_file(fs, path)
    }

    fn write_file(&mut self, _fs: Handle, _path: &str, _text: &str) -> Result<(), IoFailure> {
        self.writes += 1;
        Ok(())
    }

    fn rename_file(&mut self, _fs: Handle, _from: &str, _to: &str) -> Result<(), RenameFailure> {
        self.writes += 1;
        Ok(())
    }
}

#[test]
fn write_file_prepays_its_failure_value_even_when_the_write_succeeds() {
    let src = format!(
        "function main(fs: Fs) -> Int {{ let written = write_file(fs, \"{}\", \"\"); return 0; }}",
        "a".repeat(1024)
    );
    let program = checked(&src);
    let run = |steps| {
        let mut host = Writable::default();
        let outcome = run_main_limited(&program, &mut host, steps);
        (outcome, host.writes)
    };
    assert_eq!(run(2), (Err(Stopped::OutOfSteps), 0));
    assert_eq!(run(3), (Err(Stopped::OutOfSteps), 1));
    assert_eq!(run(4), (Ok(Value::Int(0)), 1));
}

#[test]
fn read_all_is_paid_after_it_consumes_the_input_and_the_wrapped_result_is_measured() {
    let program = checked(
        "function main(input: Stdin) -> Result[String, IoError] {\n    return read_all(input);\n}\n",
    );
    let waiting = "x".repeat(2048);
    let run = |steps| {
        let mut host = MemoryHost {
            input: waiting.clone(),
            ..MemoryHost::default()
        };
        let outcome = run_main_limited(&program, &mut host, steps);
        (outcome, host.input.len())
    };
    assert_eq!(run(2), (Err(Stopped::OutOfSteps), 0));
    assert_eq!(run(3), (Err(Stopped::OutOfSteps), 0));
    assert_eq!(
        run(4),
        (
            Ok(Value::Result(Ok(Box::new(Value::Str(waiting.clone()))))),
            0
        )
    );
}

#[test]
fn an_abort_inside_the_budget_is_still_an_abort() {
    assert!(matches!(
        limited("function main() -> Int { return 1 / 0; }", 10),
        Err(Stopped::Halt(Halt::Abort(abort))) if abort.code.id() == "R0003"
    ));
}

#[test]
fn locals_of_sibling_blocks_keep_their_own_values() {
    assert_eq!(
        returns(
            "Int",
            "var total = 0; var i = 0; while i < 3 { if i == 1 { let a = 10; total = total + a; } else { let b = 1; total = total + b; } let c = i; total = total + c; i = i + 1; } for x in [100] { let y = x; total = total + y; } match Some(1000) { Some(z) => { total = total + z; } None => {} } let w = 5; return total + w;"
        ),
        "1120"
    );
}

#[test]
fn a_for_item_keeps_its_value_across_inner_blocks_and_loops() {
    assert_eq!(
        run(
            "function f() -> Int {\n    var t = 0;\n    for x in [1, 2] {\n        let y = x;\n        t = t + y;\n        if true { let z = 10; t = t + z; }\n        t = t + x;\n    }\n    return t;\n}\nfunction main() -> Int { return f(); }"
        ),
        "26"
    );
    assert_eq!(
        returns(
            "Int",
            "var t = 0; for x in [1, 2] { let y = x; t = t + y; for q in [100] { let r = q; t = t + r; } if true { let z = 10; t = t + z; } t = t + x; } return t;"
        ),
        "226"
    );
}

#[test]
fn a_match_binding_keeps_its_value_after_an_inner_block_and_binds_in_order() {
    assert_eq!(
        returns(
            "Int",
            "var t = 0; match Some(7) { Some(v) => { if true { let k = 100; t = t + k; } while t < 150 { let w = 50; t = t + w; } t = t + v; } None => {} } return t;"
        ),
        "157"
    );
    assert_eq!(
        run(
            "enum Three { Of(Int, Int, Int), Empty }\nfunction f(t: Three) -> Int {\n    let before = 0;\n    match t {\n        Three.Of(a, _, c) => { return a - c + before; }\n        Three.Empty => { return before; }\n    }\n}\nfunction main() -> Int { return f(Three.Of(9, 5, 2)); }"
        ),
        "7"
    );
}

#[test]
fn an_inout_write_back_lands_after_blocks_reused_its_neighbours_slots() {
    assert_eq!(
        run(
            "function grow(inout total: Int) {\n    if true { let a = 5; total = total + a; }\n    for x in [7] { let b = x; total = total + b; }\n    total = total + 100;\n}\nfunction main() -> Int {\n    if true { let tmp = 1; }\n    var t = 0;\n    if true { let u = 1000; t = t + u; }\n    grow(inout t);\n    for y in [2] { grow(inout t); }\n    if true { var inner = 1; grow(inout inner); t = t + inner; }\n    return t;\n}"
        ),
        "1337"
    );
}

#[test]
fn an_inout_argument_is_still_written_back_after_a_later_argument_returns_early() {
    assert_eq!(
        run(
            "function add(inout xs: List[Int], x: Int) { push(inout xs, x); }\nfunction step(inout xs: List[Int]) -> Result[Int, String] { push(inout xs, 2); add(inout xs, Err(\"stop\")?); return Ok(0); }\nfunction main() -> List[Int] { var xs = [1]; let r = step(inout xs); if r == Err(\"stop\") { return xs; } return []; }"
        ),
        "[1, 2]"
    );
}

#[test]
fn an_inout_place_is_checked_index_by_index_before_the_next_index_runs() {
    let bump = "function bump(inout n: Int) { n = n + 1; }\n";
    assert_eq!(
        abort(&format!(
            "{bump}function main() -> Int {{ var xs = [[0]]; bump(inout xs[1][1 / 0]); return 0; }}"
        )),
        "R0002"
    );
    assert_eq!(
        abort(&format!(
            "{bump}function main() -> Int {{ var xs = [[0]]; bump(inout xs[0][1 / 0]); return 0; }}"
        )),
        "R0003"
    );
    assert_eq!(
        aborts("Int", "var xs = [[0]]; xs[1][1 / 0] = 2; return 0;"),
        "R0002"
    );
    assert_eq!(
        aborts("Int", "var xs = [[0]]; xs[0][1 / 0] = 2; return 0;"),
        "R0003"
    );
    assert_eq!(
        aborts("Int", "var xs = [[0]]; xs[1][0] = 2; return 0;"),
        "R0002"
    );
    let put = "function put(inout n: Int, v: Int) { n = v; }\n";
    assert_eq!(
        abort(&format!(
            "{put}function main() -> Int {{ var xs = [0]; put(inout xs[1], 1 / 0); return 0; }}"
        )),
        "R0002"
    );
    assert_eq!(
        abort(&format!(
            "{put}function main() -> Int {{ var xs = [0]; put(inout xs[0], 1 / 0); return 0; }}"
        )),
        "R0003"
    );
}

#[test]
fn a_place_with_a_field_between_its_indexes_is_checked_in_the_same_order() {
    let row = "struct Row { cells: List[Int] }\nfunction bump(inout n: Int) { n = n + 1; }\n";
    let program = |body: &str| {
        format!(
            "{row}function main() -> Int {{ var rows = [Row {{ cells: [0] }}]; {body} return rows[0].cells[0]; }}"
        )
    };
    assert_eq!(
        abort(&program("bump(inout rows[1].cells[1 / 0]);")),
        "R0002"
    );
    assert_eq!(
        abort(&program("bump(inout rows[0].cells[1 / 0]);")),
        "R0003"
    );
    assert_eq!(abort(&program("rows[1].cells[1 / 0] = 5;")), "R0002");
    assert_eq!(abort(&program("rows[0].cells[1 / 0] = 5;")), "R0003");
    assert_eq!(run(&program("bump(inout rows[0].cells[0]);")), "1");
    assert_eq!(run(&program("let i = 0; rows[i].cells[i] = 5;")), "5");
}

#[test]
fn a_place_of_many_literal_indexes_is_checked_in_order() {
    let depth = 32;
    let ty = format!("{}Int{}", "List[".repeat(depth), "]".repeat(depth));
    let value = format!("{}0{}", "[".repeat(depth), "]".repeat(depth));
    let place = |last: &str| format!("xs{}[{last}]", "[0]".repeat(depth - 1));
    let innermost = place("0");
    let program = |body: String| {
        format!("function main() -> Int {{ var xs: {ty} = {value}; {body} return {innermost}; }}")
    };
    assert_eq!(run(&program(format!("{} = 7;", place("0")))), "7");
    assert_eq!(abort(&program(format!("{} = 7;", place("1")))), "R0002");
    let early = format!("xs[1]{}", "[0]".repeat(depth - 2));
    assert_eq!(abort(&program(format!("{early}[1 / 0] = 7;"))), "R0002");
}

fn assert_unequal(pairs: &[(&str, &str)]) {
    for (first, second) in pairs {
        let (left, right) = (value(first), value(second));
        assert_ne!(left, right, "{first}\n{second}");
        assert_ne!(right, left, "{second}\n{first}");
        assert_eq!(left, value(first), "{first}");
    }
}

#[test]
fn values_of_different_records_or_choices_are_never_equal() {
    let point = "struct Point { x: Int }\nfunction main() -> Point { return Point { x: 1 }; }";
    let red = "enum Color { Red, Green }\nfunction main() -> Color { return Color.Red; }";
    assert_unequal(&[
        (
            point,
            "struct Point { y: Int }\nfunction main() -> Point { return Point { y: 1 }; }",
        ),
        (
            point,
            "struct Coord { x: Int }\nfunction main() -> Coord { return Coord { x: 1 }; }",
        ),
        (
            red,
            "enum Color { Red, Blue }\nfunction main() -> Color { return Color.Red; }",
        ),
        (
            red,
            "enum Shade { Red, Green }\nfunction main() -> Shade { return Shade.Red; }",
        ),
        (
            red,
            "enum Color { Red, Green(Int) }\nfunction main() -> Color { return Color.Red; }",
        ),
        (
            "enum Reply { Done, Item(Int) }\nfunction main() -> Reply { return Reply.Done; }",
            "enum Reply { Done, Item(String) }\nfunction main() -> Reply { return Reply.Done; }",
        ),
        (
            "struct Bag { items: List[Int] }\nfunction main() -> Bag { return Bag { items: [] }; }",
            "struct Bag { items: List[String] }\nfunction main() -> Bag { return Bag { items: [] }; }",
        ),
        (
            "enum Wrap { Item(Option[Int]) }\nfunction main() -> Wrap { return Wrap.Item(None); }",
            "enum Wrap { Item(Option[String]) }\nfunction main() -> Wrap { return Wrap.Item(None); }",
        ),
        (
            "struct Inner { v: Int }\nstruct Box { v: Option[Inner] }\nfunction main() -> Box { return Box { v: None }; }",
            "struct Inner { v: String }\nstruct Box { v: Option[Inner] }\nfunction main() -> Box { return Box { v: None }; }",
        ),
        (
            "enum Chain { End, Link(Int, Chain) }\nfunction main() -> Chain { return Chain.End; }",
            "enum Chain { End, Link(String, Chain) }\nfunction main() -> Chain { return Chain.End; }",
        ),
        (
            "struct Reply { r: Result[Int, String] }\nfunction main() -> Reply { return Reply { r: Ok(1) }; }",
            "struct Reply { r: Result[Int, Bool] }\nfunction main() -> Reply { return Reply { r: Ok(1) }; }",
        ),
        (
            "struct Reply { r: Result[Int, String] }\nfunction main() -> Reply { return Reply { r: Err(\"e\") }; }",
            "struct Reply { r: Result[Bool, String] }\nfunction main() -> Reply { return Reply { r: Err(\"e\") }; }",
        ),
        (
            "enum Chain { End, Link(Int, Chain) }\nfunction main() -> Chain { return Chain.End; }",
            "enum Chain { End, Link(Int, Other) }\nenum Other { End, Link(Int, Chain) }\nfunction main() -> Chain { return Chain.End; }",
        ),
    ]);
}

#[test]
fn equal_values_of_the_same_types_from_two_programs_are_equal() {
    let pairs = [
        (
            "struct Point { x: Int }\nfunction main() -> Point { return Point { x: 1 }; }",
            "enum Unused { A }\nstruct Point { x: Int }\nfunction main() -> Point { return Point { x: 1 }; }",
        ),
        (
            "enum Color { Red, Green }\nfunction main() -> Color { return Color.Green; }",
            "struct Before { a: Int }\nenum Color { Red, Green }\nfunction main() -> Color { return Color.Green; }",
        ),
        (
            "enum Chain { End, Link(Int, Chain) }\nfunction main() -> Chain { var c = Chain.End; var i = 0; while i < 3 { c = Chain.Link(i, c); i = i + 1; } return c; }",
            "struct Pad { p: Int }\nenum Chain { End, Link(Int, Chain) }\nfunction main() -> Chain { return Chain.Link(2, Chain.Link(1, Chain.Link(0, Chain.End))); }",
        ),
        (
            "struct Point { x: Int }\nfunction main() -> Point { return Point { x: 1 }; }",
            "struct Before { a: Int }\nstruct Point { x: Int }\nfunction main() -> Point { return Point { x: 1 }; }",
        ),
        (
            "enum Color { Red, Green }\nfunction main() -> Color { return Color.Green; }",
            "enum Before { A }\nenum Color { Red, Green }\nfunction main() -> Color { return Color.Green; }",
        ),
        (
            "struct Inner { v: Int }\nstruct Box { v: Option[Inner] }\nfunction main() -> Box { return Box { v: Some(Inner { v: 1 }) }; }",
            "struct Box { v: Option[Inner] }\nstruct Pad { p: Int }\nstruct Inner { v: Int }\nfunction main() -> Box { return Box { v: Some(Inner { v: 1 }) }; }",
        ),
        (
            "struct Tree { kids: List[Tree], tag: Option[Leaf] }\nenum Leaf { One(Tree) }\nfunction main() -> Tree { return Tree { kids: [], tag: None }; }",
            "enum Leaf { One(Tree) }\nstruct Tree { kids: List[Tree], tag: Option[Leaf] }\nfunction main() -> Tree { return Tree { kids: [], tag: None }; }",
        ),
    ];
    for (first, second) in pairs {
        let (left, right) = (value(first), value(second));
        assert_eq!(left, right, "{first}\n{second}");
        assert_eq!(right, left, "{second}\n{first}");
    }
}

#[test]
fn values_with_no_record_or_choice_in_them_carry_no_type_across_programs() {
    let pairs = [
        (
            "function main() -> List[Int] { return []; }",
            "function main() -> List[String] { return []; }",
        ),
        (
            "function main() -> Option[Bool] { return None; }",
            "function main() -> Option[Float] { return None; }",
        ),
        (
            "function main() -> Result[Int, String] { return Ok(1); }",
            "function main() -> Result[Int, Bool] { return Ok(1); }",
        ),
    ];
    for (first, second) in pairs {
        assert_eq!(value(first), value(second), "{first}\n{second}");
    }
}
