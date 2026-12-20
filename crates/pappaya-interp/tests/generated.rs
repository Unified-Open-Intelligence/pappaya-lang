mod common;

use common::returned;

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use pappaya_diag::Span;
use pappaya_interp::{
    Halt, Host, RenameFailure, Stopped, Stream, Undelivered, run_main, run_main_limited,
    run_program,
};
use pappaya_resolved::{
    Arg, Arith, Block, Builtin, Callee, Case, ChoiceLayout, ChoiceShape, Compare, Declared, Entry,
    Equality, Expr, ExprKind, FloatArith, Function, FunctionId, Handle, Input, IoFailure, Layout,
    Layouts, Lit, LocalId, Logic, Number, Operation, Ordered, Pattern, Place, Program,
    RecordLayout, RecordShape, Step, Stmt, Ty, Wrapper,
};

const SEED: u64 = 0x0156_5eed;
const CASES: usize = 20_000;
const MOST_LOOPS_NESTED: usize = 2;
const MOST_TURNS: i64 = 2;

const BUILTINS: [Builtin; 29] = [
    Builtin::TextLength,
    Builtin::ListLength,
    Builtin::Chars,
    Builtin::SplitWords,
    Builtin::Split,
    Builtin::Join,
    Builtin::Contains,
    Builtin::StartsWith,
    Builtin::Substring,
    Builtin::ToLower,
    Builtin::Trim,
    Builtin::IsDigit,
    Builtin::ParseInt,
    Builtin::ToString,
    Builtin::Push,
    Builtin::Get,
    Builtin::CheckedAdd,
    Builtin::CheckedSub,
    Builtin::CheckedMul,
    Builtin::Min,
    Builtin::Max,
    Builtin::Abs,
    Builtin::Clamp,
    Builtin::ReadLine,
    Builtin::ReadAll,
    Builtin::Print,
    Builtin::Write,
    Builtin::ReadFile,
    Builtin::WriteFile,
];

const EXPR_KINDS: [&str; 14] = [
    "Literal", "Local", "Negate", "Not", "Binary", "Field", "Index", "Try", "Call", "Record",
    "None", "Wrapped", "Variant", "List",
];

const STMT_KINDS: [&str; 8] = [
    "Let", "Assign", "Return", "If", "While", "For", "Match", "Expr",
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    fn pick<T: Clone>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())].clone()
    }
}

#[derive(Default)]
struct Scope {
    next: usize,
    most: usize,
    fixed: Vec<usize>,
    loops: usize,
}

impl Scope {
    fn bind(&mut self) -> LocalId {
        let local = self.next;
        self.next += 1;
        self.most = self.most.max(self.next);
        LocalId(local)
    }

    fn assignable(&self) -> Vec<usize> {
        (0..self.next)
            .filter(|local| !self.fixed.contains(local))
            .collect()
    }
}

struct Generator {
    rng: Rng,
    params: Vec<usize>,
    current: usize,
    io_error: Arc<ChoiceShape>,
    records: [Arc<RecordShape>; 2],
    tag: Arc<ChoiceShape>,
    seen: BTreeSet<String>,
}

fn at(kind: ExprKind) -> Expr {
    Expr {
        kind,
        span: Span::file_start(),
        ty: Ty::Unknown,
    }
}

fn unchecked_type() -> Declared {
    Declared::new(0, "Unchecked")
}

fn int(n: i64) -> Expr {
    at(ExprKind::Literal(Lit::Int(n)))
}

fn expr_name(kind: &ExprKind) -> &'static str {
    match kind {
        ExprKind::Literal(_) => "Literal",
        ExprKind::Local(_) => "Local",
        ExprKind::Negate(..) => "Negate",
        ExprKind::Not(_) => "Not",
        ExprKind::Binary { .. } => "Binary",
        ExprKind::Field { .. } => "Field",
        ExprKind::Index { .. } => "Index",
        ExprKind::Try(_) => "Try",
        ExprKind::Call { .. } => "Call",
        ExprKind::Record { .. } => "Record",
        ExprKind::None => "None",
        ExprKind::Wrapped { .. } => "Wrapped",
        ExprKind::Variant { .. } => "Variant",
        ExprKind::List(_) => "List",
    }
}

fn stmt_name(statement: &Stmt) -> &'static str {
    match statement {
        Stmt::Let { .. } => "Let",
        Stmt::Assign { .. } => "Assign",
        Stmt::Return { .. } => "Return",
        Stmt::If { .. } => "If",
        Stmt::While { .. } => "While",
        Stmt::For { .. } => "For",
        Stmt::Match { .. } => "Match",
        Stmt::Expr(_) => "Expr",
    }
}

impl Generator {
    fn new(seed: u64, io_error: Arc<ChoiceShape>) -> Generator {
        let record = |name: &str, fields: &[&str]| RecordLayout {
            name: name.to_string(),
            fields: fields
                .iter()
                .map(|field| (field.to_string(), Layout::Int))
                .collect(),
        };
        let layouts = Layouts {
            records: vec![record("Point", &["x", "y"]), record("Empty", &[])],
            choices: vec![ChoiceLayout {
                name: "Tag".to_string(),
                options: vec![
                    ("Only".to_string(), Vec::new()),
                    ("Pair".to_string(), vec![Layout::Int, Layout::Int]),
                ],
            }],
        };
        let (records, choices) = layouts.seal().expect("the test layouts are in range");
        let [point, empty]: [RecordShape; 2] = records.try_into().expect("two records");
        let [tag]: [ChoiceShape; 1] = choices.try_into().expect("one choice");
        Generator {
            rng: Rng(seed),
            params: Vec::new(),
            current: 0,
            io_error,
            records: [Arc::new(point), Arc::new(empty)],
            tag: Arc::new(tag),
            seen: BTreeSet::new(),
        }
    }

    fn note(&mut self, what: &str) {
        self.seen.insert(what.to_string());
    }

    fn program(&mut self) -> (Vec<Function>, Entry) {
        let inputs: Vec<Input> = (0..self.rng.below(4))
            .map(|_| match self.rng.chance(20) {
                true => Input::Arguments,
                false => Input::Handle(self.rng.pick(&Handle::ALL)),
            })
            .collect();
        if inputs.contains(&Input::Arguments) {
            self.note("Input::Arguments");
        }
        let count = 1 + self.rng.below(4);
        self.params = (0..count)
            .map(|function| match function {
                0 => inputs.len(),
                _ => self.rng.below(3),
            })
            .collect();
        let functions = (0..count).map(|index| self.function(index)).collect();
        let entry = Entry {
            function: FunctionId(0),
            inputs,
        };
        (functions, entry)
    }

    fn function(&mut self, index: usize) -> Function {
        self.current = index;
        let params = self.params[index];
        let mut scope = Scope {
            next: params,
            most: params,
            ..Scope::default()
        };
        let body = self.block(&mut scope, 3, false);
        Function {
            name: format!("f{index}"),
            span: Span::file_start(),
            params,
            modes: Vec::new(),
            ret: Ty::Unknown,
            locals: scope.most,
            variables: Vec::new(),
            body,
        }
    }

    fn block(&mut self, scope: &mut Scope, depth: usize, ends_in_return: bool) -> Block {
        let start = scope.next;
        let mut statements = Vec::new();
        for _ in 0..self.rng.below(4) {
            statements.extend(self.statements(scope, depth));
        }
        if ends_in_return {
            statements.push(returned(Some(self.expr(scope, 1))));
        }
        let locals = start..scope.next;
        scope.next = start;
        Block { statements, locals }
    }

    fn statements(&mut self, scope: &mut Scope, depth: usize) -> Vec<Stmt> {
        let deeper = depth.saturating_sub(1);
        let statements = match self.rng.below(10) {
            1 if !scope.assignable().is_empty() => {
                let target = self.place(scope, 1);
                vec![Stmt::Assign {
                    target,
                    value: self.expr(scope, 2),
                }]
            }
            2 => vec![returned(self.rng.chance(80).then(|| self.expr(scope, 2)))],
            3 if depth > 0 => {
                let arms = (0..1 + self.rng.below(2))
                    .map(|_| (self.expr(scope, 1), self.block(scope, deeper, false)))
                    .collect();
                let otherwise = self.block(scope, deeper, false);
                vec![Stmt::If {
                    arms,
                    otherwise,
                    otherwise_at: None,
                }]
            }
            4 if depth > 0 && scope.loops < MOST_LOOPS_NESTED => self.counted_loop(scope, deeper),
            5 if depth > 0 => {
                let condition = self.expr(scope, 1);
                let body = self.block(scope, deeper, true);
                self.note("Loop::WhileEndingInReturn");
                vec![Stmt::While { condition, body }]
            }
            6 if depth > 0 => {
                let list = self.expr(scope, 2);
                let item = scope.bind();
                let body = self.block(scope, deeper, false);
                scope.next = item.0;
                self.note("Loop::ForOverAList");
                vec![Stmt::For { item, list, body }]
            }
            7 if depth > 0 => vec![self.matching(scope, deeper)],
            8 => vec![Stmt::Expr(self.expr(scope, 2))],
            9 if scope.next > 0 => vec![Stmt::Expr(self.io_probe(scope))],
            _ => {
                let value = self.expr(scope, 2);
                vec![Stmt::Let {
                    local: scope.bind(),
                    value,
                }]
            }
        };
        for statement in &statements {
            self.note(stmt_name(statement));
        }
        statements
    }

    fn counted_loop(&mut self, scope: &mut Scope, depth: usize) -> Vec<Stmt> {
        let counter = scope.bind();
        self.note("Loop::CountedWhile");
        scope.fixed.push(counter.0);
        scope.loops += 1;
        let turns = 1 + self.rng.below(MOST_TURNS as usize) as i64;
        let step = Stmt::Assign {
            target: Place {
                root: counter,
                steps: Vec::new(),
            },
            value: at(ExprKind::Binary {
                operation: Operation::IntArith(Arith::Add),
                left: Box::new(at(ExprKind::Local(counter))),
                right: Box::new(int(1)),
            }),
        };
        let mut body = self.block(scope, depth, false);
        body.statements.insert(0, step);
        scope.loops -= 1;
        scope.fixed.pop();
        vec![
            Stmt::Let {
                local: counter,
                value: int(0),
            },
            Stmt::While {
                condition: at(ExprKind::Binary {
                    operation: Operation::Compare(Compare::Lt, Ordered::Int),
                    left: Box::new(at(ExprKind::Local(counter))),
                    right: Box::new(int(turns)),
                }),
                body,
            },
        ]
    }

    fn matching(&mut self, scope: &mut Scope, depth: usize) -> Stmt {
        let scrutinee = match self.rng.chance(40) {
            true => self.tagged(scope, 1),
            false => self.expr(scope, 2),
        };
        let cases = (0..1 + self.rng.below(3))
            .map(|_| {
                let start = scope.next;
                let pattern = self.pattern(scope);
                let locals = start..scope.next;
                let body = self.block(scope, depth, false);
                scope.next = start;
                Case {
                    pattern,
                    locals,
                    body,
                    span: Span::file_start(),
                }
            })
            .collect();
        Stmt::Match { scrutinee, cases }
    }

    fn pattern(&mut self, scope: &mut Scope) -> Pattern {
        match self.rng.below(5) {
            0 => Pattern::Wildcard,
            1 => Pattern::Literal(self.literal()),
            2 => Pattern::None,
            3 => {
                let wrapper = self.rng.pick(&Wrapper::ALL);
                let bind = self.rng.chance(70).then(|| scope.bind());
                Pattern::Wrapped { wrapper, bind }
            }
            _ => {
                let option = self.rng.below(3);
                let binds = (0..self.rng.below(3))
                    .map(|_| self.rng.chance(70).then(|| scope.bind()))
                    .collect();
                Pattern::Variant {
                    declared: unchecked_type(),
                    option,
                    binds,
                }
            }
        }
    }

    fn tagged(&mut self, scope: &Scope, depth: usize) -> Expr {
        let shape = match self.rng.chance(75) {
            true => self.tag.clone(),
            false => self.io_error.clone(),
        };
        let option = self.rng.below(shape.options().len());
        let values = (0..self.rng.below(3))
            .map(|_| self.expr(scope, depth))
            .collect();
        self.note("Variant");
        at(ExprKind::Variant {
            shape,
            declared: unchecked_type(),
            option,
            values,
        })
    }

    fn literal(&mut self) -> Lit {
        match self.rng.below(5) {
            0 => Lit::Int(self.rng.pick(&[0, 1, -1, 2, 7, i64::MIN, i64::MAX])),
            1 => Lit::Float(self.rng.pick(&[0.0, -0.0, 1.5, f64::NAN, f64::INFINITY])),
            2 => Lit::Bool(self.rng.chance(50)),
            3 => Lit::Str(
                self.rng
                    .pick(&["", "a b", "7", "\u{e9}", "x\ny"])
                    .to_string(),
            ),
            _ => Lit::Unit,
        }
    }

    fn leaf(&mut self, scope: &Scope) -> ExprKind {
        match self.rng.below(5) {
            0 | 1 if scope.next > 0 => ExprKind::Local(LocalId(self.rng.below(scope.next))),
            2 => ExprKind::None,
            _ => ExprKind::Literal(self.literal()),
        }
    }

    fn operation(&mut self) -> Operation {
        match self.rng.below(6) {
            0 => Operation::IntArith(self.rng.pick(&[
                Arith::Add,
                Arith::Sub,
                Arith::Mul,
                Arith::Div,
                Arith::Rem,
            ])),
            1 => Operation::FloatArith(self.rng.pick(&[
                FloatArith::Add,
                FloatArith::Sub,
                FloatArith::Mul,
                FloatArith::Div,
            ])),
            2 => Operation::Concat,
            3 => Operation::Compare(
                self.rng
                    .pick(&[Compare::Lt, Compare::Le, Compare::Gt, Compare::Ge]),
                self.rng.pick(&[Ordered::Int, Ordered::Float, Ordered::Str]),
            ),
            4 => Operation::Equality(self.rng.pick(&[Equality::Eq, Equality::Ne])),
            _ => Operation::Logic(self.rng.pick(&[Logic::And, Logic::Or])),
        }
    }

    fn expr(&mut self, scope: &Scope, depth: usize) -> Expr {
        let below = |generator: &mut Generator| Box::new(generator.expr(scope, depth - 1));
        let kind = match (depth, self.rng.below(16)) {
            (0, _) => self.leaf(scope),
            (_, 0) => ExprKind::Negate(self.rng.pick(&[Number::Int, Number::Float]), below(self)),
            (_, 1) => ExprKind::Not(below(self)),
            (_, 2) => ExprKind::Binary {
                operation: self.operation(),
                left: below(self),
                right: below(self),
            },
            (_, 3) => ExprKind::Field {
                record: below(self),
                declared: unchecked_type(),
                field: self.rng.below(3),
            },
            (_, 4) => ExprKind::Index {
                list: below(self),
                index: below(self),
            },
            (_, 5) => ExprKind::Try(below(self)),
            (_, 6 | 7) => self.call(scope, depth - 1),
            (_, 8) => {
                let shape = self.rng.pick(&self.records.clone());
                let mut positions: Vec<usize> = (0..shape.fields().len()).collect();
                if self.rng.chance(50) {
                    positions.reverse();
                }
                let fields = positions
                    .into_iter()
                    .map(|position| (position, self.expr(scope, depth - 1)))
                    .collect();
                ExprKind::Record {
                    shape,
                    declared: unchecked_type(),
                    fields,
                }
            }
            (_, 9) => ExprKind::Wrapped {
                wrapper: self.rng.pick(&Wrapper::ALL),
                value: below(self),
            },
            (_, 10) => return self.tagged(scope, depth - 1),
            (_, 11) => ExprKind::List(
                (0..self.rng.below(3))
                    .map(|_| self.expr(scope, depth - 1))
                    .collect(),
            ),
            _ => self.leaf(scope),
        };
        self.note(expr_name(&kind));
        at(kind)
    }

    fn io_probe(&mut self, scope: &Scope) -> Expr {
        let builtin = self.rng.pick(&BUILTINS[23..]);
        let handle = Arg::Value(at(ExprKind::Local(LocalId(self.rng.below(scope.next)))));
        let texts = (1..builtin.arity()).map(|_| {
            Arg::Value(at(ExprKind::Literal(Lit::Str(
                self.rng.pick(&["", "out.txt"]).to_string(),
            ))))
        });
        let args = std::iter::once(handle)
            .chain(texts.collect::<Vec<_>>())
            .collect();
        self.note("Call");
        at(ExprKind::Call {
            callee: Callee::Builtin(builtin),
            args,
        })
    }

    fn place(&mut self, scope: &Scope, depth: usize) -> Place {
        let root = LocalId(self.rng.pick(&scope.assignable()));
        let steps = (0..self.rng.below(3))
            .map(|_| match self.rng.chance(50) {
                true => Step::Field(unchecked_type(), self.rng.below(3)),
                false => Step::Index(self.expr(scope, depth)),
            })
            .collect();
        Place { root, steps }
    }

    fn call(&mut self, scope: &Scope, depth: usize) -> ExprKind {
        let later = self.current + 1..self.params.len();
        let (callee, arity) = match !later.is_empty() && self.rng.chance(30) {
            true => {
                let id = later.start + self.rng.below(later.len());
                self.note("Callee::Function");
                (Callee::Function(FunctionId(id)), self.params[id])
            }
            false => {
                let builtin = match self.rng.chance(35) {
                    true => self.rng.pick(&BUILTINS[23..]),
                    false => self.rng.pick(&BUILTINS),
                };
                (Callee::Builtin(builtin), builtin.arity())
            }
        };
        let args = (0..arity)
            .map(|_| {
                let assignable = scope.assignable();
                if !assignable.is_empty() && self.rng.chance(25) {
                    self.note("Arg::Inout");
                    return Arg::Inout(self.place(scope, depth));
                }
                if scope.next > 0 && self.rng.chance(50) {
                    return Arg::Value(at(ExprKind::Local(LocalId(self.rng.below(scope.next)))));
                }
                Arg::Value(self.expr(scope, depth))
            })
            .collect();
        ExprKind::Call { callee, args }
    }
}

#[derive(Default)]
struct RecordingHost {
    input: Vec<&'static str>,
    wrong_kind: Vec<String>,
    io_calls: usize,
    trace: Vec<String>,
}

impl RecordingHost {
    fn reached(&mut self, call: &str, given: Handle, wanted: Handle) {
        self.io_calls += 1;
        if given != wanted {
            self.wrong_kind
                .push(format!("{call} was given {}", given.name()));
        }
    }
}

impl Host for RecordingHost {
    fn arguments(&self) -> Vec<String> {
        vec!["a".to_string(), "7".to_string()]
    }

    fn read_line(&mut self, input: Handle) -> Result<Option<String>, IoFailure> {
        self.reached("read_line", input, Handle::Stdin);
        self.trace.push(format!("read_line({})", input.name()));
        Ok(self.input.pop().map(str::to_string))
    }

    fn read_all(&mut self, input: Handle) -> Result<String, IoFailure> {
        self.reached("read_all", input, Handle::Stdin);
        self.trace.push(format!("read_all({})", input.name()));
        Ok(self.input.drain(..).collect())
    }

    fn write(&mut self, stream: Stream, text: &str) -> Result<(), Undelivered> {
        self.io_calls += 1;
        self.trace.push(format!("write({stream:?}, {text:?})"));
        Ok(())
    }

    fn read_file(&mut self, fs: Handle, path: &str) -> Result<String, IoFailure> {
        self.reached("read_file", fs, Handle::Fs);
        self.trace
            .push(format!("read_file({}, {path:?})", fs.name()));
        match path.is_empty() {
            true => Err(IoFailure::NotFound),
            false => Ok(format!("contents of {path}")),
        }
    }

    fn write_file(&mut self, fs: Handle, path: &str, text: &str) -> Result<(), IoFailure> {
        self.reached("write_file", fs, Handle::Fs);
        self.trace
            .push(format!("write_file({}, {path:?}, {text:?})", fs.name()));
        Ok(())
    }

    fn rename_file(&mut self, fs: Handle, from: &str, to: &str) -> Result<(), RenameFailure> {
        self.reached("rename_file", fs, Handle::Fs);
        self.trace
            .push(format!("rename_file({}, {from:?}, {to:?})", fs.name()));
        Ok(())
    }
}

#[derive(Default, Debug)]
struct Tally {
    refused_by_new: usize,
    values: usize,
    aborts: usize,
    malformed: usize,
    io_calls: usize,
}

fn run_case(program: &Program, whole: bool, tally: &mut Tally) -> Result<(), String> {
    let mut host = RecordingHost {
        input: vec!["7", "a line"],
        ..RecordingHost::default()
    };
    let outcome = catch_unwind(AssertUnwindSafe(|| match whole {
        false => run_main(program, &mut host).map(drop),
        true => run_program(program, &mut host).map(drop),
    }))
    .map_err(|_| "the interpreter panicked".to_string())?;
    match outcome {
        Ok(()) => tally.values += 1,
        Err(Halt::Abort(_)) => tally.aborts += 1,
        Err(Halt::Malformed(_)) => tally.malformed += 1,
    }
    tally.io_calls += host.io_calls;
    match host.wrong_kind.is_empty() {
        true => Ok(()),
        false => Err(format!(
            "a handle of the wrong kind reached the host: {:?}",
            host.wrong_kind
        )),
    }
}

fn limited_run_agrees(program: &Program) -> Result<(), String> {
    let outcome = |limited: bool| {
        let mut host = RecordingHost {
            input: vec!["7", "a line"],
            ..RecordingHost::default()
        };
        let outcome = catch_unwind(AssertUnwindSafe(|| match limited {
            false => format!("{:?}", run_main(program, &mut host)),
            true => match run_main_limited(program, &mut host, u64::MAX) {
                Err(Stopped::OutOfSteps) => "out of steps".to_string(),
                Err(Stopped::Halt(halt)) => format!("{:?}", Err::<(), _>(halt)),
                Ok(value) => format!("{:?}", Ok::<_, Halt>(value)),
            },
        }))
        .map_err(|_| format!("the interpreter panicked (limited: {limited})"))?;
        Ok::<_, String>((outcome, host.trace))
    };
    let (unlimited, limited) = (outcome(false)?, outcome(true)?);
    match unlimited == limited {
        true => Ok(()),
        false => Err(format!(
            "a limited run differs: {unlimited:?} without a budget, {limited:?} with u64::MAX steps"
        )),
    }
}

#[test]
fn every_program_new_accepts_runs_without_a_panic_or_a_wrong_handle_at_the_host() {
    let io_error = Arc::new(IoFailure::shape());
    let mut tally = Tally::default();
    let mut seen = BTreeSet::new();
    let mut failures = Vec::new();
    for case in 0..CASES {
        let seed = SEED.wrapping_add(case as u64);
        let mut generator = Generator::new(seed, io_error.clone());
        let (functions, entry) = generator.program();
        let Ok(program) =
            Program::new(functions, entry, io_error.clone(), (Vec::new(), Vec::new()))
        else {
            tally.refused_by_new += 1;
            continue;
        };
        seen.extend(generator.seen);
        for whole in [false, true] {
            if let Err(problem) = run_case(&program, whole, &mut tally) {
                failures.push(format!(
                    "case {case} (seed {seed:#x}, run_program: {whole}): {problem}"
                ));
            }
        }
        if let Err(problem) = limited_run_agrees(&program) {
            failures.push(format!("case {case} (seed {seed:#x}): {problem}"));
        }
    }
    eprintln!("{tally:?}");
    assert_eq!(failures, [] as [String; 0], "{tally:?}");
    assert_eq!(tally.refused_by_new, 0, "{tally:?}");
    let expected: BTreeSet<String> = EXPR_KINDS
        .iter()
        .chain(&STMT_KINDS)
        .chain(&[
            "Callee::Function",
            "Arg::Inout",
            "Input::Arguments",
            "Loop::CountedWhile",
            "Loop::WhileEndingInReturn",
            "Loop::ForOverAList",
        ])
        .map(|kind| kind.to_string())
        .collect();
    assert_eq!(
        expected.difference(&seen).collect::<Vec<_>>(),
        [] as [&String; 0]
    );
    assert_eq!(
        (tally.values, tally.aborts, tally.malformed, tally.io_calls),
        (14_712, 40, 25_248, 1_448),
        "{tally:?}"
    );
}
