use pappaya_check::check;
use pappaya_check::env::Globals;
use pappaya_check::resolved::*;
use pappaya_syntax::parse;

fn resolved(src: &str) -> Program {
    check(&parse(src).expect("test program parses"))
        .unwrap_or_else(|diagnostics| panic!("test program must pass the checker: {diagnostics:?}"))
}

fn main_body(program: &Program) -> &[Stmt] {
    &program.function(program.main()).body.statements
}

fn returned(src: &str) -> ExprKind {
    let program = resolved(src);
    match main_body(&program).last() {
        Some(Stmt::Return {
            value: Some(value), ..
        }) => value.kind.clone(),
        other => panic!("main does not end in `return value;`: {other:?}"),
    }
}

fn returns(result_type: &str, body: &str) -> ExprKind {
    returned(&format!("function main() -> {result_type} {{ {body} }}"))
}

fn operation(result_type: &str, value: &str) -> Operation {
    match returns(result_type, &format!("return {value};")) {
        ExprKind::Binary { operation, .. } => operation,
        other => panic!("{other:?}"),
    }
}

fn callee(result_type: &str, value: &str) -> Callee {
    match returns(result_type, &format!("return {value};")) {
        ExprKind::Call { callee, .. } => callee,
        other => panic!("{other:?}"),
    }
}

#[test]
fn main_is_found_by_position() {
    let program = resolved("function helper() {}\nfunction main() {}");
    assert_eq!(program.main(), FunctionId(1));
    assert_eq!(program.function(program.main()).name, "main");
    let names: Vec<&str> = program
        .functions()
        .iter()
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(names, ["helper", "main"]);
}

#[test]
fn a_call_names_its_callee() {
    let src = "function helper() -> Int { return 1; }\nfunction main() -> Int { return helper(); }";
    assert!(matches!(
        returned(src),
        ExprKind::Call { callee: Callee::Function(FunctionId(0)), ref args } if args.is_empty()
    ));
    assert_eq!(callee("Int", "abs(-1)"), Callee::Builtin(Builtin::Abs));
    assert_eq!(
        callee("Int", "len(\"ab\")"),
        Callee::Builtin(Builtin::TextLength)
    );
    assert_eq!(
        callee("Int", "len([1])"),
        Callee::Builtin(Builtin::ListLength)
    );
    assert_eq!(
        callee("Option[Int]", "get([1], 0)"),
        Callee::Builtin(Builtin::Get)
    );
}

#[test]
fn a_constant_becomes_its_value() {
    assert_eq!(
        returned("let LIMIT = 3;\nfunction main() -> Int { return LIMIT; }"),
        ExprKind::Literal(Lit::Int(3))
    );
    assert_eq!(
        returned("let NAME = \"pa\";\nfunction main() -> String { return NAME; }"),
        ExprKind::Literal(Lit::Str("pa".into()))
    );
}

#[test]
fn a_field_is_its_position_in_the_record() {
    let src = "struct Point { x: Int, y: Int }
               function main() -> Int { let p = Point { y: 2, x: 1 }; return p.y; }";
    let program = resolved(src);
    let body = main_body(&program);
    match &body[0] {
        Stmt::Let {
            value:
                Expr {
                    kind:
                        ExprKind::Record {
                            shape,
                            declared,
                            fields,
                        },
                    ..
                },
            ..
        } => {
            assert_eq!(shape.name(), "Point");
            assert_eq!(declared.name(), "Point");
            assert_eq!(shape.fields().collect::<Vec<_>>(), ["x", "y"]);
            let positions: Vec<usize> = fields.iter().map(|(position, _)| *position).collect();
            assert_eq!(positions, [1, 0]);
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        &body[1],
        Stmt::Return {
            value: Some(Expr {
                kind: ExprKind::Field {
                    field: 1,
                    declared,
                    ..
                },
                ..
            }),
            ..
        } if declared.name() == "Point"
    ));
}

#[test]
fn options_are_typed() {
    let reply = "enum Reply { Spoken(String), Silent }";
    match returned(&format!(
        "{reply}\nfunction main() -> Reply {{ return Reply.Silent; }}"
    )) {
        ExprKind::Variant {
            shape,
            declared,
            option,
            values,
        } => {
            assert_eq!(shape.name(), "Reply");
            assert_eq!(declared.name(), "Reply");
            assert_eq!(shape.options().collect::<Vec<_>>(), ["Spoken", "Silent"]);
            assert_eq!(shape.option(1), Some("Silent"));
            assert_eq!(shape.option(2), None);
            assert_eq!(option, 1);
            assert!(values.is_empty());
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        returns("Option[Int]", "return Some(1);"),
        ExprKind::Wrapped {
            wrapper: Wrapper::Some,
            ..
        }
    ));
    assert!(matches!(
        returns("Result[Int, String]", "return Err(\"no\");"),
        ExprKind::Wrapped {
            wrapper: Wrapper::Err,
            ..
        }
    ));
    assert_eq!(returns("Option[Int]", "return None;"), ExprKind::None);
}

#[test]
fn patterns_are_typed_and_bind_slots() {
    let src = "enum Reply { Spoken(String, Int), Silent }
               function main() -> Int {
                   let reply = Reply.Silent;
                   match reply {
                       Reply.Spoken(_, n) => { return n; }
                       Reply.Silent => { return 0; }
                   }
               }";
    let program = resolved(src);
    let Stmt::Match { cases, .. } = &main_body(&program)[1] else {
        panic!("{:?}", main_body(&program));
    };
    let patterns: Vec<(&str, usize, &[Option<LocalId>])> = cases
        .iter()
        .map(|case| match &case.pattern {
            Pattern::Variant {
                declared,
                option,
                binds,
            } => (declared.name(), *option, binds.as_slice()),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        patterns,
        [
            ("Reply", 0, [None, Some(LocalId(1))].as_slice()),
            ("Reply", 1, [].as_slice())
        ]
    );
    let src = "function main() -> Int {
                   let found = get([4], 0);
                   match found {
                       Some(n) => { return n; }
                       None => { return 0; }
                   }
               }";
    let program = resolved(src);
    let Stmt::Match { cases, .. } = &main_body(&program)[1] else {
        panic!("{:?}", main_body(&program));
    };
    assert_eq!(
        cases[0].pattern,
        Pattern::Wrapped {
            wrapper: Wrapper::Some,
            bind: Some(LocalId(1))
        }
    );
    assert_eq!(cases[1].pattern, Pattern::None);
}

#[test]
fn operators_carry_their_operand_types() {
    assert_eq!(operation("Int", "1 + 2"), Operation::IntArith(Arith::Add));
    assert_eq!(operation("Int", "7 % 2"), Operation::IntArith(Arith::Rem));
    assert_eq!(
        operation("Float", "1.0 / 2.0"),
        Operation::FloatArith(FloatArith::Div)
    );
    assert_eq!(operation("String", "\"a\" + \"b\""), Operation::Concat);
    assert_eq!(
        operation("Bool", "\"a\" < \"b\""),
        Operation::Compare(Compare::Lt, Ordered::Str)
    );
    assert_eq!(
        operation("Bool", "1.0 >= 2.0"),
        Operation::Compare(Compare::Ge, Ordered::Float)
    );
    assert_eq!(
        operation("Bool", "[1] == [2]"),
        Operation::Equality(Equality::Eq)
    );
    assert_eq!(
        operation("Bool", "true or false"),
        Operation::Logic(Logic::Or)
    );
    assert!(matches!(
        returns("Float", "let x = 1.5; return -x;"),
        ExprKind::Negate(Number::Float, _)
    ));
}

#[test]
fn every_local_in_scope_has_its_own_slot_and_sibling_blocks_share() {
    let src = "function f(a: Int, inout b: Int) {
                   let c = a;
                   if c > 0 { let d = 1; b = d; } else { let d = 2; b = d; }
               }
               function main() {}";
    let program = resolved(src);
    let f = program.function(FunctionId(0));
    let names: Vec<&str> = f
        .variables
        .iter()
        .map(|variable| variable.name.as_str())
        .collect();
    assert_eq!((f.params, f.locals), (2, 4));
    assert_eq!(names, vec!["a", "b", "c", "d", "d"]);
    assert!(f.variables.iter().all(|variable| variable.ty == Ty::Int));
    assert_eq!(f.modes, vec![Mode::Read, Mode::Inout]);
    assert_eq!(f.ret, Ty::Unit);
    assert!(matches!(
        &f.body.statements[0],
        Stmt::Let {
            local: LocalId(2),
            ..
        }
    ));
    let Stmt::If {
        arms, otherwise, ..
    } = &f.body.statements[1]
    else {
        panic!("{:?}", f.body.statements[1]);
    };
    for block in [&arms[0].1, otherwise] {
        assert!(matches!(
            block.statements[0],
            Stmt::Let {
                local: LocalId(3),
                ..
            }
        ));
    }
}

#[test]
fn an_inout_argument_and_an_assignment_target_are_places() {
    let src = "struct Box { n: Int }
               function bump(inout n: Int) { n = n + 1; }
               function main() {
                   var boxes = [Box { n: 1 }];
                   bump(inout boxes[0].n);
                   boxes[0].n = 5;
               }";
    let program = resolved(src);
    let body = main_body(&program);
    let Stmt::Expr(Expr {
        kind: ExprKind::Call { args, .. },
        ..
    }) = &body[1]
    else {
        panic!("{body:?}");
    };
    let [Arg::Inout(place)] = args.as_slice() else {
        panic!("{args:?}");
    };
    assert_eq!(place.root, LocalId(0));
    assert!(matches!(
        place.steps.as_slice(),
        [Step::Index(_), Step::Field(declared, 0)] if declared.name() == "Box"
    ));
    let Stmt::Assign { target, .. } = &body[2] else {
        panic!("{body:?}");
    };
    assert_eq!(target.root, LocalId(0));
    assert!(matches!(
        target.steps.as_slice(),
        [Step::Index(_), Step::Field(declared, 0)] if declared.name() == "Box"
    ));
}

#[test]
fn main_records_the_inputs_it_asks_for_in_order() {
    let program = resolved("function main(args: List[String], out: Stdout, fs: Fs) {}");
    assert_eq!(
        program.inputs(),
        [
            Input::Arguments,
            Input::Handle(Handle::Stdout),
            Input::Handle(Handle::Fs)
        ]
    );
    assert!(resolved("function main() {}").inputs().is_empty());
}

#[test]
fn io_errors_are_a_built_in_choice() {
    let program = resolved("function main() {}");
    assert_eq!(program.io_error().name(), IO_ERROR);
    let options: Vec<&str> = IoFailure::ALL
        .iter()
        .map(|failure| failure.name())
        .collect();
    assert_eq!(program.io_error().options().collect::<Vec<_>>(), options);
    let padded = resolved("struct Pad { a: Int }\nenum Other { A(Int), B }\nfunction main() {}");
    assert_eq!(**padded.io_error(), **program.io_error());
    assert_eq!(**program.io_error(), **padded.io_error());
    assert_eq!(padded.io_error().name(), IO_ERROR);
    assert_eq!(padded.io_error().options().collect::<Vec<_>>(), options);
    assert_eq!(IoFailure::NotText.option(), 2);
    let read = returned(
        "function main(fs: Fs) -> Result[String, IoError] { return read_file(fs, \"x\"); }",
    );
    assert!(matches!(
        read,
        ExprKind::Call {
            callee: Callee::Builtin(Builtin::ReadFile),
            ..
        }
    ));
}

#[test]
fn an_expression_that_needs_its_context_carries_the_filled_type() {
    let src = "function main() -> Bool {
                   let xs: List[Int] = [1];
                   return [] == xs;
               }";
    let program = resolved(src);
    let Some(Stmt::Return {
        value: Some(value), ..
    }) = main_body(&program).last()
    else {
        panic!("main ends in `return value;`");
    };
    let ExprKind::Binary { left, right, .. } = &value.kind else {
        panic!("`[] == xs` is a binary expression");
    };
    assert_eq!(value.ty, Ty::Bool);
    assert_eq!(left.ty, Ty::list(Ty::Int));
    assert_eq!(right.ty, Ty::list(Ty::Int));
}

#[test]
fn the_program_carries_its_records_and_choices() {
    let src = "struct Item { name: String, count: Int }
               enum Reply { Spoken(String), Silent }
               function main() {}";
    let program = resolved(src);
    let item = &program.records()[0];
    assert_eq!(item.name, "Item");
    assert_eq!(item.types, vec![Ty::Str, Ty::Int]);
    let names: Vec<&str> = program
        .choices()
        .iter()
        .map(|choice| choice.name.as_str())
        .collect();
    assert_eq!(names, vec!["IoError", "Reply"]);
    assert_eq!(program.choices()[1].payloads, vec![vec![Ty::Str], vec![]]);
}

#[test]
fn a_block_local_gives_its_slot_back_when_the_block_ends() {
    let program = resolved(
        "function f(n: Int) -> Int {\n    if n > 0 {\n        let a = 1;\n        let b = 2;\n    } else {\n        let c = 3;\n    }\n    let d = 4;\n    return d;\n}\nfunction main() {}",
    );
    let f = &program.functions()[0];
    assert_eq!(f.name, "f");
    assert_eq!(f.locals, 3);
    assert_eq!(f.body.locals, 1..2);
    let Stmt::If {
        arms, otherwise, ..
    } = &f.body.statements[0]
    else {
        panic!("{:?}", f.body.statements[0]);
    };
    assert_eq!(arms[0].1.locals, 1..3);
    assert_eq!(otherwise.locals, 1..2);
    let Stmt::Let { local, .. } = &f.body.statements[1] else {
        panic!("{:?}", f.body.statements[1]);
    };
    assert_eq!(*local, LocalId(1));
}

#[test]
fn a_for_item_and_a_match_binding_give_their_slots_to_the_next_local() {
    let program = resolved(
        "function f() -> Int {\n    for x in [1] {}\n    let y = 2;\n    match Some(3) {\n        Some(z) => {}\n        None => {}\n    }\n    let w = 4;\n    return y + w;\n}\nfunction main() {}",
    );
    let f = &program.functions()[0];
    let statements = &f.body.statements;
    let Stmt::For { item, .. } = &statements[0] else {
        panic!("{:?}", statements[0]);
    };
    let Stmt::Let { local: y, .. } = &statements[1] else {
        panic!("{:?}", statements[1]);
    };
    assert_eq!(item, y);
    let Stmt::Match { cases, .. } = &statements[2] else {
        panic!("{:?}", statements[2]);
    };
    let bound: Vec<LocalId> = cases[0].pattern.binds().collect();
    let Stmt::Let { local: w, .. } = &statements[3] else {
        panic!("{:?}", statements[3]);
    };
    assert_eq!(bound, [*w]);
    assert_ne!(y, w);
    assert_eq!(f.locals, 2);
}

#[test]
fn a_loop_item_moved_onto_a_live_local_is_refused() {
    let program = resolved("function main() -> Int { let keep = 7; for n in [1] {} return keep; }");
    let mut functions = program.functions().to_vec();
    let main = &mut functions[program.main().0];
    let Stmt::For { item, .. } = &mut main.body.statements[1] else {
        panic!("{:?}", main.body.statements[1]);
    };
    assert_eq!(*item, LocalId(1));
    *item = LocalId(0);
    let entry = Entry {
        function: program.main(),
        inputs: program.inputs().to_vec(),
    };
    assert_eq!(
        Program::new(
            functions,
            entry,
            program.io_error().clone(),
            (program.records().to_vec(), program.choices().to_vec()),
        )
        .expect_err("a loop over a live local is refused")
        .to_string(),
        "in `main`: a binding takes slot 0, but the next free slot is 1"
    );
}

#[test]
fn pattern_bindings_take_slots_in_the_order_they_are_written() {
    let program = resolved(
        "enum Three { Of(Int, Int, Int), Empty }\nfunction f(t: Three) -> Int {\n    let before = 0;\n    match t {\n        Three.Of(a, _, c) => { return a - c + before; }\n        Three.Empty => { return before; }\n    }\n}\nfunction main() -> Int { return f(Three.Of(9, 5, 2)); }",
    );
    let f = &program.functions()[0];
    let Stmt::Match { cases, .. } = &f.body.statements[1] else {
        panic!("{:?}", f.body.statements[1]);
    };
    let Pattern::Variant { binds, .. } = &cases[0].pattern else {
        panic!("{:?}", cases[0].pattern);
    };
    assert_eq!(binds, &[Some(LocalId(2)), None, Some(LocalId(3))]);
    assert_eq!(
        cases[0].pattern.binds().collect::<Vec<_>>(),
        [LocalId(2), LocalId(3)]
    );
    assert_eq!(cases[0].locals, 2..4);
    assert_eq!(cases[1].locals, 2..2);
    assert_eq!(f.locals, 4);
}

fn record_shape_in(src: &str, name: &str) -> std::sync::Arc<RecordShape> {
    let ast = parse(src).expect("test program parses");
    let mut diagnostics = Vec::new();
    let globals = Globals::collect(&ast, &mut diagnostics);
    assert_eq!(diagnostics, []);
    let (declared, _) = globals.record_named(name).expect("the record is declared");
    std::sync::Arc::clone(globals.record_shape(declared))
}

#[test]
fn a_record_or_choice_shape_is_found_through_the_globals_that_declared_it() {
    let ast = parse(
        "struct Point { x: Int, y: Int }\nenum Color { Red, Green(Int) }\nfunction main() {}",
    )
    .expect("test program parses");
    let mut diagnostics = Vec::new();
    let globals = Globals::collect(&ast, &mut diagnostics);
    assert_eq!(diagnostics, []);
    let (declared, record) = globals.record_named("Point").expect("Point is declared");
    let shape = globals.record_shape(declared);
    assert_eq!(record.name, "Point");
    assert_eq!(shape.name(), "Point");
    assert_eq!(shape.fields().collect::<Vec<_>>(), ["x", "y"]);
    let (declared, choice) = globals.choice_named("Color").expect("Color is declared");
    let shape = globals.choice_shape(declared);
    assert_eq!(choice.name, "Color");
    assert_eq!(shape.name(), "Color");
    assert_eq!(shape.options().collect::<Vec<_>>(), ["Red", "Green"]);
    assert!(globals.record_named("Color").is_none());
    assert!(globals.choice_named("Point").is_none());
}

#[test]
fn a_failed_type_comparison_fails_again_and_a_proven_one_stays_proven() {
    let a = record_shape_in("struct A { x: Int }\nfunction main() {}", "A");
    let b = record_shape_in("struct B { x: Int }\nfunction main() {}", "B");
    let mut cache = SameTypes::default();
    assert!(!a.same_type(&b, &mut cache));
    assert!(!a.same_type(&b, &mut cache));

    let left = "struct A { x: Int }\nstruct C { y: Int }\nfunction main() {}";
    let right = "struct A { x: Int }\nstruct C { y: String }\nfunction main() {}";
    let ast_left = parse(left).expect("parses");
    let ast_right = parse(right).expect("parses");
    let mut diagnostics = Vec::new();
    let globals_left = Globals::collect(&ast_left, &mut diagnostics);
    let globals_right = Globals::collect(&ast_right, &mut diagnostics);
    assert_eq!(diagnostics, []);
    let shape = |globals: &Globals<'_>, name: &str| {
        let (declared, _) = globals.record_named(name).expect("declared");
        std::sync::Arc::clone(globals.record_shape(declared))
    };
    let mut cache = SameTypes::default();
    assert!(shape(&globals_left, "A").same_type(&shape(&globals_right, "A"), &mut cache));
    assert!(!shape(&globals_left, "C").same_type(&shape(&globals_right, "C"), &mut cache));
    assert!(!shape(&globals_left, "C").same_type(&shape(&globals_right, "C"), &mut cache));
    assert!(!a.same_type(&b, &mut cache));
    assert!(shape(&globals_left, "A").same_type(&shape(&globals_right, "A"), &mut cache));
}
