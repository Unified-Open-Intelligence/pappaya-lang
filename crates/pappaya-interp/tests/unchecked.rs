mod common;

use common::returned;

use std::sync::Arc;

use pappaya_check::check;
use pappaya_diag::Span;
use pappaya_interp::{
    Halt, Host, MemoryHost, RenameFailure, Stopped, Stream, Undelivered, run_main,
    run_main_limited, run_program,
};
use pappaya_resolved::{
    Arg, Block, Builtin, Callee, Case, Choice, ChoiceLayout, ChoiceShape, Declared, Entry,
    Equality, Expr, ExprKind, Function, FunctionId, Handle, Input, IoFailure, Layout, Layouts, Lit,
    LocalId, Operation, Pattern, Program, Record, Stmt, Ty,
};
use pappaya_syntax::parse;

fn expr(kind: ExprKind) -> Expr {
    Expr {
        kind,
        span: Span::file_start(),
        ty: Ty::Unknown,
    }
}

fn no_types() -> (Vec<Record>, Vec<Choice>) {
    (Vec::new(), Vec::new())
}

fn seven() -> Box<Expr> {
    Box::new(expr(ExprKind::Literal(Lit::Int(7))))
}

fn returning(kind: ExprKind) -> Program {
    let main = Function {
        name: "main".to_string(),
        span: Span::file_start(),
        params: 0,
        modes: Vec::new(),
        ret: Ty::Unknown,
        locals: 0,
        variables: Vec::new(),
        body: Block {
            statements: vec![returned(Some(expr(kind)))],
            locals: 0..0,
        },
    };
    let entry = Entry {
        function: FunctionId(0),
        inputs: Vec::new(),
    };
    Program::new(vec![main], entry, Arc::new(IoFailure::shape()), no_types())
        .expect("Program::new checks structure and slots, not types")
}

fn refusal(kind: ExprKind) -> String {
    let program = returning(kind);
    let from_main = run_main(&program, &mut MemoryHost::default());
    let from_program = run_program(&program, &mut MemoryHost::default());
    let from_limited = run_main_limited(&program, &mut MemoryHost::default(), u64::MAX);
    match (from_main, from_program, from_limited) {
        (
            Err(Halt::Malformed(problem)),
            Err(Halt::Malformed(again)),
            Err(Stopped::Halt(Halt::Malformed(limited))),
        ) if problem == again && problem == limited => problem,
        other => panic!("expected the same Malformed from every entry point, got {other:?}"),
    }
}

#[test]
fn a_program_the_checker_never_proved_is_refused_not_a_panic() {
    assert_eq!(
        refusal(ExprKind::Not(seven())),
        "this program was not proven by the checker: a value should be a Bool, but it is 7"
    );
    assert_eq!(
        refusal(ExprKind::Field {
            record: seven(),
            declared: Declared::new(0, "Point"),
            field: 0
        }),
        "this program was not proven by the checker: a value should be a record with a field at 0, but it is 7"
    );
    assert_eq!(
        refusal(ExprKind::Try(seven())),
        "this program was not proven by the checker: a value should be a Result, but it is 7"
    );
    assert_eq!(
        refusal(ExprKind::Call {
            callee: Callee::Builtin(Builtin::TextLength),
            args: vec![Arg::Value(*seven())],
        }),
        "this program was not proven by the checker: a value should be a String, but it is 7"
    );
    assert_eq!(
        refusal(ExprKind::Call {
            callee: Callee::Builtin(Builtin::Chars),
            args: vec![Arg::Value(*seven())],
        }),
        "this program was not proven by the checker: a value should be a String, but it is 7"
    );
}

fn main_with(inputs: Vec<Input>, locals: usize, statements: Vec<Stmt>) -> Program {
    let main = Function {
        name: "main".to_string(),
        span: Span::file_start(),
        params: inputs.len(),
        modes: Vec::new(),
        ret: Ty::Unknown,
        locals,
        variables: Vec::new(),
        body: Block {
            statements,
            locals: 0..0,
        },
    };
    let entry = Entry {
        function: FunctionId(0),
        inputs,
    };
    Program::new(vec![main], entry, Arc::new(IoFailure::shape()), no_types())
        .expect("Program::new checks structure and slots, not types")
}

fn on_both_entry_points(program: &Program) -> (String, String) {
    let waiting = "a line\n".to_string();
    let mut outcomes = Vec::new();
    for entry in 0..3 {
        let mut host = MemoryHost {
            input: waiting.clone(),
            ..MemoryHost::default()
        };
        let problem = match entry {
            0 => run_main(program, &mut host).map(drop),
            1 => run_program(program, &mut host).map(drop),
            _ => run_main_limited(program, &mut host, u64::MAX)
                .map(drop)
                .map_err(|stopped| match stopped {
                    Stopped::Halt(halt) => halt,
                    Stopped::OutOfSteps => panic!("u64::MAX steps ran out"),
                }),
        };
        assert_eq!(host.input, waiting, "the host's input was read");
        assert_eq!((host.stdout.as_str(), host.stderr.as_str()), ("", ""));
        outcomes.push(problem);
    }
    match (outcomes.remove(0), outcomes.remove(0), outcomes.remove(0)) {
        (
            Err(Halt::Malformed(problem)),
            Err(Halt::Malformed(again)),
            Err(Halt::Malformed(limited)),
        ) if problem == again && problem == limited => (problem, again),
        other => panic!("expected the same Malformed from every entry point, got {other:?}"),
    }
}

fn handle_call(builtin: Builtin, handle: Handle) -> Program {
    let text = || Arg::Value(expr(ExprKind::Literal(Lit::Str("x".to_string()))));
    let mut args = vec![Arg::Value(expr(ExprKind::Local(LocalId(0))))];
    args.extend((1..builtin.arity()).map(|_| text()));
    main_with(
        vec![Input::Handle(handle)],
        1,
        vec![returned(Some(expr(ExprKind::Call {
            callee: Callee::Builtin(builtin),
            args,
        })))],
    )
}

#[test]
fn a_handle_of_the_wrong_kind_never_reaches_the_host() {
    let cases = [
        (Builtin::ReadLine, Handle::Stdin),
        (Builtin::ReadAll, Handle::Stdin),
        (Builtin::ReadFile, Handle::Fs),
        (Builtin::WriteFile, Handle::Fs),
        (Builtin::Print, Handle::Stdout),
        (Builtin::Write, Handle::Stdout),
    ];
    let mut pairs = 0;
    for (builtin, wanted) in cases {
        for given in Handle::ALL {
            let fits = given == wanted
                || matches!(builtin, Builtin::Print | Builtin::Write) && given == Handle::Stderr;
            if fits {
                continue;
            }
            let (problem, _) = on_both_entry_points(&handle_call(builtin, given));
            let wanted = match builtin {
                Builtin::Print | Builtin::Write => "Stdout or Stderr",
                _ => wanted.name(),
            };
            assert_eq!(
                problem,
                format!(
                    "this program was not proven by the checker: a value should be {wanted}, but it is {}",
                    given.name()
                ),
                "{builtin:?} given {given:?}"
            );
            pairs += 1;
        }
    }
    assert_eq!(pairs, 16);
    let mut host = MemoryHost {
        input: "a line\n".to_string(),
        ..MemoryHost::default()
    };
    let read = run_main(&handle_call(Builtin::ReadLine, Handle::Stdin), &mut host);
    assert_eq!(
        read.map(|value| value.to_string()),
        Ok("Ok(Some(\"a line\"))".to_string())
    );
    assert_eq!(host.input, "");
}

fn tag() -> Arc<ChoiceShape> {
    let layouts = Layouts {
        records: Vec::new(),
        choices: vec![ChoiceLayout {
            name: "Tag".to_string(),
            options: vec![
                ("Only".to_string(), Vec::new()),
                ("Pair".to_string(), vec![Layout::Int, Layout::Int]),
            ],
        }],
    };
    let (_, choices) = layouts.seal().expect("the test layouts are in range");
    let [tag]: [ChoiceShape; 1] = choices.try_into().expect("one choice");
    Arc::new(tag)
}

fn matched(option: usize, carried: usize, binds: usize) -> Program {
    let values = (0..carried)
        .map(|n| expr(ExprKind::Literal(Lit::Int(n as i64 + 7))))
        .collect();
    let pattern = Pattern::Variant {
        declared: Declared::new(0, "Tag"),
        option,
        binds: (0..binds).map(|n| Some(LocalId(n))).collect(),
    };
    let body = Block {
        statements: vec![returned(Some(expr(ExprKind::Literal(Lit::Int(1)))))],
        locals: binds..binds,
    };
    main_with(
        Vec::new(),
        binds,
        vec![
            Stmt::Match {
                scrutinee: expr(ExprKind::Variant {
                    shape: tag(),
                    declared: Declared::new(0, "Tag"),
                    option,
                    values,
                }),
                cases: vec![Case {
                    span: Span::file_start(),
                    pattern,
                    locals: 0..binds,
                    body,
                }],
            },
            returned(Some(expr(ExprKind::Literal(Lit::Int(0))))),
        ],
    )
}

#[test]
fn a_pattern_binding_more_or_fewer_values_than_its_option_carries_is_refused() {
    for (option, carried, binds) in [(1, 1, 2), (1, 2, 1), (0, 0, 1)] {
        let (problem, _) = on_both_entry_points(&matched(option, carried, binds));
        assert_eq!(
            problem,
            format!(
                "this program was not proven by the checker: a pattern for option {option} takes {binds} value(s), but the value carries {carried}"
            )
        );
    }
    for (option, carried) in [(0, 0), (1, 2)] {
        let mut host = MemoryHost::default();
        assert_eq!(
            run_main(&matched(option, carried, carried), &mut host).map(|value| value.to_string()),
            Ok("1".to_string())
        );
    }
}

#[test]
fn the_interpreter_does_not_recheck_types_so_a_mistyped_comparison_gives_a_value() {
    let program = returning(ExprKind::Binary {
        operation: Operation::Equality(Equality::Eq),
        left: seven(),
        right: Box::new(expr(ExprKind::Literal(Lit::Bool(true)))),
    });
    let mut host = MemoryHost::default();
    assert_eq!(
        run_main(&program, &mut host).map(|value| value.to_string()),
        Ok("false".to_string())
    );
    assert_eq!(run_program(&program, &mut host), Ok(0));
    assert_eq!(host.stdout, "false\n");
}

fn same_halt_from_every_entry_point(program: &Program) -> Halt {
    let from_main = run_main(program, &mut MemoryHost::default()).map(|value| value.to_string());
    let from_program =
        run_program(program, &mut MemoryHost::default()).map(|status| status.to_string());
    let from_limited = run_main_limited(program, &mut MemoryHost::default(), u64::MAX)
        .map(|value| value.to_string());
    match (from_main, from_program, from_limited) {
        (Err(halt), Err(again), Err(Stopped::Halt(limited)))
            if halt == again && halt == limited =>
        {
            halt
        }
        other => panic!("expected the same Halt from every entry point, got {other:?}"),
    }
}

const DOWN_TO_CHARS: &str = "function down(n: Int) -> List[String] {\n    if n == 0 {\n        return chars(\"x\");\n    }\n    return down(n - 1);\n}\n\nfunction main() -> List[String] {\n    return down(9998);\n}\n";

fn down_to_chars_of_seven() -> Program {
    let checked = check(&parse(DOWN_TO_CHARS).expect("parses")).expect("checks");
    let mut functions = checked.functions().to_vec();
    let down = functions
        .iter_mut()
        .find(|function| function.name == "down")
        .expect("down");
    let Stmt::If { arms, .. } = &mut down.body.statements[0] else {
        panic!("down starts with an if");
    };
    let Stmt::Return {
        value: Some(call), ..
    } = &mut arms[0].1.statements[0]
    else {
        panic!("the if returns");
    };
    let ExprKind::Call { args, .. } = &mut call.kind else {
        panic!("it returns a call");
    };
    args[0] = Arg::Value(*seven());
    let entry = Entry {
        function: checked.main(),
        inputs: checked.inputs().to_vec(),
    };
    Program::new(
        functions,
        entry,
        checked.io_error().clone(),
        (checked.records().to_vec(), checked.choices().to_vec()),
    )
    .expect("Program::new checks structure and slots, not types")
}

#[test]
fn every_entry_point_checks_depth_and_the_handle_before_a_built_in_is_priced() {
    match same_halt_from_every_entry_point(&down_to_chars_of_seven()) {
        Halt::Abort(abort) => assert_eq!(abort.code.id(), "R0004"),
        other => panic!("expected R0004, got {other:?}"),
    }
    let write_to_stdin = main_with(
        vec![Input::Handle(Handle::Stdin)],
        1,
        vec![returned(Some(expr(ExprKind::Call {
            callee: Callee::Builtin(Builtin::WriteFile),
            args: vec![
                Arg::Value(expr(ExprKind::Local(LocalId(0)))),
                Arg::Value(*seven()),
                Arg::Value(expr(ExprKind::Literal(Lit::Str(String::new())))),
            ],
        })))],
    );
    assert_eq!(
        same_halt_from_every_entry_point(&write_to_stdin),
        Halt::Malformed(
            "this program was not proven by the checker: a value should be Fs, but it is Stdin"
                .to_string()
        )
    );
}

struct CountedWrites {
    host: MemoryHost,
    writes: usize,
}

impl Host for CountedWrites {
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

    fn write_file(&mut self, fs: Handle, path: &str, text: &str) -> Result<(), IoFailure> {
        self.writes += 1;
        self.host.write_file(fs, path, text)
    }

    fn rename_file(&mut self, fs: Handle, from: &str, to: &str) -> Result<(), RenameFailure> {
        self.writes += 1;
        self.host.rename_file(fs, from, to)
    }
}

#[test]
fn write_file_checks_its_text_before_it_is_paid() {
    let program = main_with(
        vec![Input::Handle(Handle::Fs)],
        1,
        vec![returned(Some(expr(ExprKind::Call {
            callee: Callee::Builtin(Builtin::WriteFile),
            args: vec![
                Arg::Value(expr(ExprKind::Local(LocalId(0)))),
                Arg::Value(expr(ExprKind::Literal(Lit::Str("a".repeat(1024))))),
                Arg::Value(*seven()),
            ],
        })))],
    );
    let mut host = CountedWrites {
        host: MemoryHost::default(),
        writes: 0,
    };
    let outcome = run_main_limited(&program, &mut host, 2);
    assert_eq!(
        (outcome, host.writes),
        (
            Err(Stopped::Halt(Halt::Malformed(
                "this program was not proven by the checker: a value should be a String, but it is 7"
                    .to_string()
            ))),
            0
        )
    );
    assert_eq!(
        same_halt_from_every_entry_point(&program),
        Halt::Malformed(
            "this program was not proven by the checker: a value should be a String, but it is 7"
                .to_string()
        )
    );
}
