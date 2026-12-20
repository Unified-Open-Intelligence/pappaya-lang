use std::sync::Arc;

use pappaya_diag::Span;
use pappaya_resolved::{
    Arg, Block, Builtin, Callee, Choice, ChoiceLayout, ChoiceShape, Declared, Entry, Expr,
    ExprKind, Function, FunctionId, Input, IoFailure, Layout, Layouts, Lit, LocalId, Pattern,
    Program, Record, RecordLayout, RecordShape, Stmt, Ty, Wrapper,
};

fn io_error() -> Arc<ChoiceShape> {
    Arc::new(IoFailure::shape())
}

fn sealed(
    records: Vec<RecordLayout>,
    choices: Vec<ChoiceLayout>,
) -> (Vec<RecordShape>, Vec<ChoiceShape>) {
    Layouts { records, choices }
        .seal()
        .expect("the test layouts are in range")
}

fn record(name: &str, fields: &[&str]) -> RecordShape {
    let layout = RecordLayout {
        name: name.to_string(),
        fields: fields
            .iter()
            .map(|field| (field.to_string(), Layout::Int))
            .collect(),
    };
    let (records, _) = sealed(vec![layout], Vec::new());
    let [shape]: [RecordShape; 1] = records.try_into().expect("one record");
    shape
}

fn choice(name: &str, options: &[&str]) -> ChoiceShape {
    let layout = ChoiceLayout {
        name: name.to_string(),
        options: options
            .iter()
            .map(|option| (option.to_string(), vec![Layout::Str]))
            .collect(),
    };
    let (_, choices) = sealed(Vec::new(), vec![layout]);
    let [shape]: [ChoiceShape; 1] = choices.try_into().expect("one choice");
    shape
}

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

fn function(name: &str, params: usize, locals: usize, statements: Vec<Stmt>) -> Function {
    Function {
        name: name.to_string(),
        span: Span::file_start(),
        params,
        modes: Vec::new(),
        ret: Ty::Unit,
        locals,
        variables: Vec::new(),
        body: Block {
            statements,
            locals: params..locals,
        },
    }
}

fn entry(inputs: Vec<Input>) -> Entry {
    Entry {
        function: FunctionId(0),
        inputs,
    }
}

fn problem(functions: Vec<Function>, inputs: Vec<Input>) -> String {
    Program::new(functions, entry(inputs), io_error(), no_types())
        .expect_err("a malformed program is refused")
        .to_string()
}

fn returned(value: Option<Expr>) -> Stmt {
    Stmt::Return {
        value,
        span: Span::file_start(),
    }
}

fn returning(kind: ExprKind) -> Vec<Stmt> {
    vec![returned(Some(expr(kind)))]
}

#[test]
fn a_well_formed_program_is_accepted() {
    let main = function(
        "main",
        0,
        1,
        vec![
            Stmt::Let {
                local: LocalId(0),
                value: expr(ExprKind::List(Vec::new())),
            },
            returned(Some(expr(ExprKind::Local(LocalId(0))))),
        ],
    );
    assert!(Program::new(vec![main], entry(Vec::new()), io_error(), no_types()).is_ok());
}

#[test]
fn references_the_interpreter_follows_must_exist() {
    assert_eq!(
        problem(Vec::new(), Vec::new()),
        "the entry is function 0 of 0"
    );
    assert_eq!(
        problem(
            vec![function("main", 0, 0, Vec::new())],
            vec![Input::Arguments]
        ),
        "in `main`: the entry asks for 1 inputs but takes 0 parameters"
    );
    assert_eq!(
        problem(
            vec![function(
                "main",
                0,
                1,
                returning(ExprKind::Local(LocalId(1)))
            )],
            Vec::new()
        ),
        "in `main`: slot 1 is used where only slots below 0 hold values"
    );
    let call = |id: usize, args: Vec<Arg>| ExprKind::Call {
        callee: Callee::Function(FunctionId(id)),
        args,
    };
    assert_eq!(
        problem(
            vec![function("main", 0, 0, returning(call(1, Vec::new())))],
            Vec::new()
        ),
        "in `main`: a call to function 1 of 1"
    );
    assert_eq!(
        problem(
            vec![
                function("main", 0, 0, returning(call(1, Vec::new()))),
                function("f", 1, 1, Vec::new()),
            ],
            Vec::new()
        ),
        "in `main`: a call to `f` with 0 arguments for 1 parameters"
    );
    let mut wide = function("main", 0, 1, Vec::new());
    wide.body.locals = 0..2;
    assert_eq!(
        problem(vec![wide], Vec::new()),
        "in `main`: a block frees slots 0..2, but its own bindings are slots 0..0"
    );
    assert_eq!(
        problem(
            vec![function("main", 2, 1, Vec::new())],
            vec![Input::Arguments; 2]
        ),
        "in `main`: 2 parameters but only 1 slots"
    );
}

#[test]
fn record_literals_and_options_must_fit_their_shapes() {
    let point = Arc::new(record("Point", &["x", "y"]));
    let one = || expr(ExprKind::Literal(Lit::Int(1)));
    let record = |fields: Vec<(usize, Expr)>| {
        returning(ExprKind::Record {
            shape: Arc::clone(&point),
            declared: Declared::new(0, "Point"),
            fields,
        })
    };
    for (fields, message) in [
        (
            vec![(0, one())],
            "in `main`: a `Point` literal leaves a field unset",
        ),
        (
            vec![(0, one()), (0, one())],
            "in `main`: a `Point` literal sets field 0 of 2 twice or out of range",
        ),
        (
            vec![(0, one()), (2, one())],
            "in `main`: a `Point` literal sets field 2 of 2 twice or out of range",
        ),
    ] {
        assert_eq!(
            problem(vec![function("main", 0, 0, record(fields))], Vec::new()),
            message
        );
    }
    let variant = returning(ExprKind::Variant {
        shape: io_error(),
        declared: Declared::new(0, "IoError"),
        option: 4,
        values: Vec::new(),
    });
    assert_eq!(
        problem(vec![function("main", 0, 0, variant)], Vec::new()),
        "in `main`: option 4 of `IoError`, which has 4"
    );
}

fn one() -> Expr {
    expr(ExprKind::Literal(Lit::Int(1)))
}

fn block(locals: std::ops::Range<usize>, statements: Vec<Stmt>) -> Block {
    Block { statements, locals }
}

#[test]
fn what_would_panic_the_interpreter_is_refused() {
    let short = choice("IoError", &["NotFound"]);
    assert_eq!(
        Program::new(
            vec![function("main", 0, 0, Vec::new())],
            entry(Vec::new()),
            Arc::new(short),
            no_types()
        )
        .expect_err("an IoError missing options is refused")
        .to_string(),
        "`IoError` has the options [\"NotFound\"], not [\"NotFound\", \"Denied\", \"NotText\", \"Failed\"]"
    );
    let mut endless = function("main", 0, 0, Vec::new());
    endless.locals = usize::MAX;
    assert_eq!(
        problem(vec![endless], Vec::new()),
        format!(
            "in `main`: the frame has {} slots, but at most 0 are in use at once",
            usize::MAX
        )
    );
    let abs = returning(ExprKind::Call {
        callee: Callee::Builtin(Builtin::Abs),
        args: Vec::new(),
    });
    assert_eq!(
        problem(vec![function("main", 0, 0, abs)], Vec::new()),
        "in `main`: a call to Abs with 0 arguments for 1"
    );
    let outer = Stmt::Let {
        local: LocalId(0),
        value: one(),
    };
    let inner = Stmt::If {
        otherwise_at: None,
        arms: Vec::new(),
        otherwise: block(
            0..2,
            vec![Stmt::Let {
                local: LocalId(1),
                value: one(),
            }],
        ),
    };
    assert_eq!(
        problem(vec![function("main", 0, 2, vec![outer, inner])], Vec::new()),
        "in `main`: a block frees slots 0..2, but its own bindings are slots 1..2"
    );
    let walk = Stmt::For {
        item: LocalId(0),
        list: expr(ExprKind::List(Vec::new())),
        body: block(0..1, Vec::new()),
    };
    assert_eq!(
        problem(vec![function("main", 0, 1, vec![walk])], Vec::new()),
        "in `main`: a block frees slots 0..1, but its own bindings are slots 1..1"
    );
}

fn let_at(slot: usize) -> Stmt {
    Stmt::Let {
        local: LocalId(slot),
        value: one(),
    }
}

fn read(slot: usize) -> Stmt {
    Stmt::Expr(expr(ExprKind::Local(LocalId(slot))))
}

fn owning(
    name: &str,
    locals: usize,
    own: std::ops::Range<usize>,
    statements: Vec<Stmt>,
) -> Function {
    let mut built = function(name, 0, locals, statements);
    built.body.locals = own;
    built
}

#[test]
fn a_binding_takes_the_next_free_slot_and_never_a_live_one() {
    let keep_then_loop = |item: usize| {
        let walk = Stmt::For {
            item: LocalId(item),
            list: expr(ExprKind::List(vec![one()])),
            body: block(2..2, Vec::new()),
        };
        let keep = returned(Some(expr(ExprKind::Local(LocalId(0)))));
        owning("main", 2, 0..1, vec![let_at(0), walk, keep])
    };
    assert!(
        Program::new(
            vec![keep_then_loop(1)],
            entry(Vec::new()),
            io_error(),
            no_types()
        )
        .is_ok()
    );
    assert_eq!(
        problem(vec![keep_then_loop(0)], Vec::new()),
        "in `main`: a binding takes slot 0, but the next free slot is 1"
    );
    assert_eq!(
        problem(vec![owning("main", 2, 0..2, vec![let_at(1)])], Vec::new()),
        "in `main`: a binding takes slot 1, but the next free slot is 0"
    );
    assert_eq!(
        problem(vec![owning("main", 0, 0..0, vec![let_at(0)])], Vec::new()),
        "in `main`: a binding takes slot 0 of 0"
    );
}

#[test]
fn a_slot_is_read_only_while_its_binding_lives() {
    let expired = vec![
        Stmt::If {
            otherwise_at: None,
            arms: Vec::new(),
            otherwise: block(0..1, vec![let_at(0)]),
        },
        read(0),
    ];
    assert_eq!(
        problem(vec![function("main", 0, 1, expired)], Vec::new()),
        "in `main`: slot 0 is used where only slots below 0 hold values"
    );
    let assigned = vec![Stmt::Assign {
        target: pappaya_resolved::Place {
            root: LocalId(0),
            steps: Vec::new(),
        },
        value: one(),
    }];
    assert_eq!(
        problem(vec![function("main", 0, 0, assigned)], Vec::new()),
        "in `main`: slot 0 is used where only slots below 0 hold values"
    );
    let lent_after_its_block = vec![
        Stmt::If {
            otherwise_at: None,
            arms: Vec::new(),
            otherwise: block(0..1, vec![let_at(0)]),
        },
        Stmt::Expr(expr(ExprKind::Call {
            callee: Callee::Function(FunctionId(1)),
            args: vec![Arg::Inout(pappaya_resolved::Place {
                root: LocalId(0),
                steps: Vec::new(),
            })],
        })),
    ];
    assert_eq!(
        problem(
            vec![
                function("main", 0, 1, lent_after_its_block),
                function("helper", 1, 1, Vec::new())
            ],
            Vec::new()
        ),
        "in `main`: slot 0 is used where only slots below 0 hold values"
    );
}

#[test]
fn a_block_and_a_case_free_exactly_their_own_bindings() {
    let keeps_its_own = vec![Stmt::If {
        otherwise_at: None,
        arms: Vec::new(),
        otherwise: block(0..0, vec![let_at(0)]),
    }];
    assert_eq!(
        problem(vec![function("main", 0, 1, keeps_its_own)], Vec::new()),
        "in `main`: a block frees slots 0..0, but its own bindings are slots 0..1"
    );
    let inverted = vec![Stmt::If {
        otherwise_at: None,
        arms: Vec::new(),
        otherwise: block(std::ops::Range { start: 1, end: 0 }, Vec::new()),
    }];
    assert_eq!(
        problem(
            vec![function(
                "main",
                0,
                1,
                vec![let_at(0)].into_iter().chain(inverted).collect()
            )],
            Vec::new()
        ),
        "in `main`: a block frees slots 1..0, but its own bindings are slots 1..1"
    );
    let matched = |locals: std::ops::Range<usize>| {
        vec![Stmt::Match {
            scrutinee: expr(ExprKind::Wrapped {
                wrapper: Wrapper::Some,
                value: Box::new(one()),
            }),
            cases: vec![pappaya_resolved::Case {
                span: Span::file_start(),
                pattern: Pattern::Wrapped {
                    wrapper: Wrapper::Some,
                    bind: Some(LocalId(0)),
                },
                locals,
                body: block(1..1, vec![read(0)]),
            }],
        }]
    };
    let mut fits = function("main", 0, 1, matched(0..1));
    fits.body.locals = 0..0;
    assert!(Program::new(vec![fits], entry(Vec::new()), io_error(), no_types()).is_ok());
    let mut keeps = function("main", 0, 1, matched(0..0));
    keeps.body.locals = 0..0;
    assert_eq!(
        problem(vec![keeps], Vec::new()),
        "in `main`: a case frees slots 0..0, but its own bindings are slots 0..1"
    );
}

#[test]
fn a_binding_past_the_last_slot_is_refused_without_overflow() {
    let mut helper = function("helper", usize::MAX, usize::MAX, vec![let_at(0)]);
    helper.body.locals = 0..0;
    assert_eq!(
        problem(vec![function("main", 0, 0, Vec::new()), helper], Vec::new()),
        format!(
            "in `helper`: a binding takes slot 0, but the next free slot is {}",
            usize::MAX
        )
    );
    let mut last = function("helper", usize::MAX, usize::MAX, vec![let_at(usize::MAX)]);
    last.body.locals = usize::MAX..usize::MAX;
    assert_eq!(
        problem(vec![function("main", 0, 0, Vec::new()), last], Vec::new()),
        format!(
            "in `helper`: a binding takes slot {} of {}",
            usize::MAX,
            usize::MAX
        )
    );
    let binds_nothing = function("helper", usize::MAX, usize::MAX, Vec::new());
    assert_eq!(binds_nothing.body.locals, usize::MAX..usize::MAX);
    assert!(
        Program::new(
            vec![function("main", 0, 0, Vec::new()), binds_nothing],
            entry(Vec::new()),
            io_error(),
            no_types()
        )
        .is_ok()
    );
}

#[test]
fn a_wrong_io_error_shape_names_what_differs() {
    let refused = |shape: ChoiceShape| {
        Program::new(
            vec![function("main", 0, 0, Vec::new())],
            entry(Vec::new()),
            Arc::new(shape),
            no_types(),
        )
        .expect_err("a different IoError is refused")
        .to_string()
    };
    let renamed = choice("Other", &["NotFound", "Denied", "NotText", "Failed"]);
    assert_eq!(
        refused(renamed),
        "the I/O error choice is named `Other`, not `IoError`"
    );
    let reordered = choice("IoError", &["Denied", "NotFound", "NotText", "Failed"]);
    assert_eq!(
        refused(reordered),
        "`IoError` has the options [\"Denied\", \"NotFound\", \"NotText\", \"Failed\"], not [\"NotFound\", \"Denied\", \"NotText\", \"Failed\"]"
    );
    let carrying_in = |changed: IoFailure, payload: Vec<Layout>| {
        let mut options: Vec<(String, Vec<Layout>)> = IoFailure::ALL
            .iter()
            .map(|failure| (failure.name().to_string(), vec![Layout::Str]))
            .collect();
        options[changed.option()].1 = payload;
        let (_, choices) = sealed(
            Vec::new(),
            vec![ChoiceLayout {
                name: "IoError".to_string(),
                options,
            }],
        );
        let [shape]: [ChoiceShape; 1] = choices.try_into().expect("one choice");
        shape
    };
    let carrying = |payload: Vec<Layout>| carrying_in(IoFailure::NotFound, payload);
    assert_eq!(
        refused(carrying(vec![Layout::Int, Layout::Bool])),
        "`IoError` option `NotFound` carries [Int, Bool], not [Str]"
    );
    assert_eq!(
        refused(carrying(Vec::new())),
        "`IoError` option `NotFound` carries [], not [Str]"
    );
    assert_eq!(
        refused(carrying(vec![Layout::Int])),
        "`IoError` option `NotFound` carries [Int], not [Str]"
    );
    for (failure, payload, carried) in [
        (IoFailure::Denied, Vec::new(), "[]"),
        (
            IoFailure::NotText,
            vec![Layout::Str, Layout::Str],
            "[Str, Str]",
        ),
        (IoFailure::Failed, vec![Layout::Bool], "[Bool]"),
    ] {
        assert_eq!(
            refused(carrying_in(failure, payload)),
            format!(
                "`IoError` option `{}` carries {carried}, not [Str]",
                failure.name()
            )
        );
    }
    assert!(
        Program::new(
            vec![function("main", 0, 0, Vec::new())],
            entry(Vec::new()),
            Arc::new(carrying(vec![Layout::Str])),
            no_types(),
        )
        .is_ok()
    );
}

#[test]
fn program_new_checks_structure_and_slots_not_types() {
    let seven = expr(ExprKind::Literal(Lit::Int(7)));
    let not_seven = returning(ExprKind::Not(Box::new(seven)));
    assert!(
        Program::new(
            vec![function("main", 0, 0, not_seven)],
            entry(Vec::new()),
            io_error(),
            no_types()
        )
        .is_ok(),
        "`Program::new` accepts the structurally valid expression"
    );
}

#[test]
fn a_block_reads_like_the_list_of_statements_it_was() {
    let body = block(0..1, vec![let_at(0), read(0)]);
    assert_eq!(body.first(), Some(&let_at(0)));
    assert_eq!(body.len(), 2);
    assert_eq!((&body).into_iter().count(), 2);
    let mut seen = 0;
    for statement in &body {
        assert!(matches!(statement, Stmt::Let { .. } | Stmt::Expr(_)));
        seen += 1;
    }
    assert_eq!(seen, 2);
}

#[test]
fn layouts_that_name_a_type_they_do_not_hold_are_refused() {
    let pointing = |layout: Layout| Layouts {
        records: vec![RecordLayout {
            name: "Box".to_string(),
            fields: vec![("inner".to_string(), layout)],
        }],
        choices: Vec::new(),
    };
    let refusal = |layouts: Layouts| {
        layouts
            .seal()
            .expect_err("layouts naming a missing type are refused")
            .to_string()
    };
    assert!(pointing(Layout::Record(0)).seal().is_ok());
    assert_eq!(
        refusal(pointing(Layout::Record(1))),
        "record `Box` field `inner` names record 1 of 1"
    );
    assert_eq!(
        refusal(pointing(Layout::Choice(0))),
        "record `Box` field `inner` names choice 0 of 0"
    );
    assert_eq!(
        refusal(pointing(Layout::List(Box::new(Layout::Option(Box::new(
            Layout::Record(2)
        )))))),
        "record `Box` field `inner` names record 2 of 1"
    );
    assert_eq!(
        refusal(pointing(Layout::Result(
            Box::new(Layout::Int),
            Box::new(Layout::Choice(3))
        ))),
        "record `Box` field `inner` names choice 3 of 0"
    );
    let payload = Layouts {
        records: Vec::new(),
        choices: vec![ChoiceLayout {
            name: "Tag".to_string(),
            options: vec![("Only".to_string(), vec![Layout::Int, Layout::Record(0)])],
        }],
    };
    assert_eq!(
        refusal(payload),
        "choice `Tag` option `Only` value 1 names record 0 of 0"
    );
}
