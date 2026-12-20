use std::collections::{BTreeSet, HashMap, HashSet};
use std::num::NonZeroU32;

use pappaya_check::{BuiltinReturns, BuiltinSlot};
use pappaya_diag::{Code, Span};
use pappaya_syntax::ast::{
    self, Arg, Arith, BinOp, Block, Compare, EnumDef, Equality, Expr, ExprKind, FnDef, Ident, Item,
    Lit, Logic, Mode, Pattern, StructDef, UnOp, VariantDef, Wrapper,
};

use pappaya_syntax::lexer::Tok;

use crate::explain::Explained;
use crate::fix::{Candidate, Edit};
use crate::ir::{
    self, Cmp, Cond, KindIr, Node, Op, Pat, ProcRef, Sides, Stmt, Test, Val, WrittenAt,
};
use crate::refusal::{Blamed, GCode, Refusal};
use crate::tally::Tally;
use crate::text::Text;
use crate::ty::Ty;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Handles {
    pub stdin: bool,
    pub stdout: bool,
    pub stderr: bool,
    pub fs: bool,
}

impl Handles {
    fn union(self, other: Handles) -> Handles {
        Handles {
            stdin: self.stdin || other.stdin,
            stdout: self.stdout || other.stdout,
            stderr: self.stderr || other.stderr,
            fs: self.fs || other.fs,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Sig {
    params: Vec<(String, Ty, Mode)>,
    giving: Option<Ty>,
    propagates: bool,
    handles: Handles,
}

impl Sig {
    fn result(&self) -> Ty {
        let ok = self.giving.clone().unwrap_or(Ty::Unit);
        if self.propagates { io_result(ok) } else { ok }
    }
}

#[derive(Debug, Clone)]
struct Helper {
    name: String,
    line: String,
    first_reader: usize,
}

#[derive(Debug, Clone, Default)]
struct World {
    records: HashMap<String, Vec<(String, Ty)>>,
    choices: HashMap<String, Vec<(String, Vec<Ty>)>>,
    constants: HashMap<String, Ty>,
    adjectives: HashMap<String, Ty>,
    procs: HashMap<String, Sig>,
    main: Sig,
    uses_arguments: bool,
    helper: Option<Helper>,
    kind_words: crate::ty::KindWords,
}

impl World {
    fn sig(&self, function: &str) -> Sig {
        if function == "main" {
            self.main.clone()
        } else {
            self.procs.get(function).cloned().unwrap_or_default()
        }
    }

    fn param(&self, function: &str, index: usize) -> (Ty, Mode) {
        if function == "main" {
            return (Ty::List(Box::new(Ty::Str)), Mode::Read);
        }
        self.sig(function)
            .params
            .get(index)
            .map_or((Ty::Unknown, Mode::Read), |(_, ty, mode)| {
                (ty.clone(), *mode)
            })
    }
}

#[derive(Debug, Clone, Default)]
struct Facts {
    handles: Handles,
    callees: BTreeSet<String>,
    io_failing: bool,
    main_list: bool,
}

pub fn sentence_span(sentence: usize) -> Span {
    Span {
        sentence: sentence
            .checked_add(1)
            .and_then(|number| u32::try_from(number).ok())
            .and_then(NonZeroU32::new)
            .expect("a program has fewer than 2^32 sentences")
            .into(),
        ..Span::default()
    }
}

pub fn span_sentence(span: Span) -> Option<usize> {
    usize::try_from(span.sentence?.get() - 1).ok()
}

fn ident(text: &str, span: Span) -> Ident {
    Ident {
        text: text.to_string(),
        span,
    }
}

fn expr(kind: ExprKind, span: Span) -> Expr {
    Expr { kind, span }
}

fn stmt(kind: ast::StmtKind, span: Span) -> ast::Stmt {
    ast::Stmt { kind, span }
}

fn block(stmts: Vec<ast::Stmt>, span: Span) -> Block {
    Block { stmts, span }
}

fn call(name: &str, args: Vec<Arg>, span: Span) -> Expr {
    expr(
        ExprKind::Call {
            callee: ident(name, span),
            args,
        },
        span,
    )
}

fn arg(value: Expr) -> Arg {
    let span = value.span;
    Arg {
        mode: Mode::Read,
        value,
        span,
    }
}

fn name(text: &str, span: Span) -> Expr {
    expr(ExprKind::Name(ident(text, span)), span)
}

fn lit(value: Lit, span: Span) -> Expr {
    expr(ExprKind::Lit(value), span)
}

fn names_in(program: &ir::Program) -> HashSet<String> {
    let mut out = HashSet::new();
    for procedure in &program.procedures {
        out.insert(procedure.name.clone());
        out.extend(function_names(&procedure.params, &procedure.body));
    }
    out.extend(function_names(&[], &program.main));
    for record in &program.records {
        out.extend(record.fields.iter().map(|(field, _)| field.clone()));
    }
    out
}

fn function_names(params: &[ir::Param], body: &[Node]) -> HashSet<String> {
    let mut out: HashSet<String> = params.iter().map(|p| p.name.clone()).collect();
    collect_names(body, &mut out);
    out
}

fn collect_names(body: &[Node], out: &mut HashSet<String>) {
    for node in body {
        match &node.stmt {
            Stmt::Let { name, .. }
            | Stmt::NumberOr { name, .. }
            | Stmt::Ask { name, .. }
            | Stmt::ReadLine { name }
            | Stmt::ReadRest { name }
            | Stmt::ReadFile { name, .. } => {
                out.insert(name.strict.clone());
            }
            Stmt::ForEach { item, .. } => {
                out.insert(item.strict.clone());
            }
            Stmt::Count { counter, .. } => {
                out.insert(counter.strict.clone());
            }
            Stmt::Depending { cases, .. } => {
                for case in cases {
                    out.extend(
                        crate::program::pattern_binds(&case.pattern)
                            .into_iter()
                            .map(|b| b.strict),
                    );
                }
            }
            _ => {}
        }
        crate::program::visit_vals(&node.stmt, &mut |v| {
            if let Val::Local(n) = v {
                out.insert(n.clone());
            }
        });
        crate::program::for_each_body(&node.stmt, &mut |b| collect_names(b, out));
    }
}

fn known_position(position: &Val) -> Option<i64> {
    match position {
        Val::Int(at) => Some(*at),
        Val::Negative(inner) => known_position(inner).map(|at| -at),
        _ => None,
    }
}

fn smallest(from: u32, taken: &HashSet<String>, stems: &[&str]) -> u32 {
    (from..)
        .find(|k| {
            stems
                .iter()
                .all(|stem| !taken.contains(&format!("{stem}_{k}")))
        })
        .expect("some number past every taken name is free")
}

pub struct Mapped {
    pub program: ast::Program,
    pub notes: Vec<(u32, Note)>,
}

pub enum Note {
    Unkept(String),
    Sides(Ty, Ty),
    Divided {
        dropping: bool,
        after: Option<usize>,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum Holder {
    Some,
    Success,
    Failure,
}

#[derive(Clone)]
enum Shape {
    List(Vec<Option<u32>>),
    Wrapped(Holder, Option<u32>),
}

struct Held {
    by: u32,
    shape: Shape,
}

#[derive(Clone, Copy)]
struct Placed {
    head: Option<usize>,
    gives_back: Option<usize>,
    added_return: Option<usize>,
}

fn written_at(sentence: Option<usize>) -> Span {
    sentence.map_or_else(Span::default, sentence_span)
}

fn last_sentence(nodes: &[Node]) -> Option<usize> {
    nodes
        .iter()
        .map(|node| {
            let mut last = Some(node.sentence);
            crate::program::for_each_branch(&node.stmt, &mut |sentence, body| {
                last = last.max(sentence).max(last_sentence(body));
            });
            last
        })
        .max()
        .flatten()
}

enum Unit {
    Adjective(usize),
    Procedure(usize),
    Main(usize),
}

fn units_in_reading_order(program: &ir::Program) -> Vec<Unit> {
    let mut units: Vec<(usize, Unit)> = program
        .adjectives
        .iter()
        .enumerate()
        .map(|(index, adjective)| (adjective.sentence, Unit::Adjective(index)))
        .chain(
            program
                .procedures
                .iter()
                .enumerate()
                .map(|(index, procedure)| (procedure.sentence, Unit::Procedure(index))),
        )
        .chain(
            program
                .main
                .iter()
                .enumerate()
                .map(|(index, node)| (node.sentence, Unit::Main(index))),
        )
        .collect();
    units.sort_by_key(|(sentence, _)| *sentence);
    units.into_iter().map(|(_, unit)| unit).collect()
}

pub fn map(program: &ir::Program, text: &Text, tally: &mut Tally) -> Option<Mapped> {
    let mut world = declared_world(program);
    let (facts, main_facts) = settle_propagation(&mut world, program, text);
    spread_handles(&mut world, &facts, &main_facts);
    let mut items = kind_items(program);
    let mut notes = Vec::new();
    let mut noted = 0;
    for constant in &program.constants {
        items.push(constant_item(&world, text, constant, &mut noted));
    }
    let mut adjectives: Vec<Option<Item>> = vec![None; program.adjectives.len()];
    let mut procedures: Vec<Option<Item>> = vec![None; program.procedures.len()];
    let mut main = Mapper::for_main(&world, text);
    main.prepare(&[], &program.main);
    let mut main_stmts = Vec::new();
    for unit in units_in_reading_order(program) {
        if tally.full() {
            return None;
        }
        tally.mapped_one();
        let refusals = match unit {
            Unit::Adjective(index) => {
                let mut mapper = Mapper::for_values(&world, text).noting_from(noted);
                adjectives[index] = Some(mapper.adjective_item(&program.adjectives[index]));
                noted = mapper.noted;
                notes.extend(mapper.notes);
                mapper.refusals
            }
            Unit::Procedure(index) => {
                let procedure = &program.procedures[index];
                let mut mapper =
                    Mapper::for_procedure(&world, text, &procedure.name).noting_from(noted);
                let def = mapper.function(
                    &procedure.name,
                    &procedure.params,
                    &procedure.body,
                    Placed {
                        head: Some(procedure.sentence),
                        gives_back: Some(procedure.sentence),
                        added_return: Some(procedure.sentence),
                    },
                );
                procedures[index] = Some(Item::Function(def));
                noted = mapper.noted;
                notes.extend(mapper.notes);
                mapper.refusals
            }
            Unit::Main(index) => {
                main.noted = noted;
                main.step(&program.main[index], &mut main_stmts);
                noted = main.noted;
                notes.append(&mut main.notes);
                std::mem::take(&mut main.refusals)
            }
        };
        tally.push_all(refusals);
    }
    if tally.full() {
        return None;
    }
    items.extend(adjectives.into_iter().flatten());
    items.extend(procedures.into_iter().flatten());
    items.extend(helper_item(&world));
    let main_sentence = program.main.first().map(|n| n.sentence);
    let gives_back_sentence = program
        .gives_back
        .as_ref()
        .map(|(n, _)| *n)
        .or(main_sentence);
    let def = main.finish(
        "main",
        main_stmts,
        Placed {
            head: main_sentence,
            gives_back: gives_back_sentence,
            added_return: last_sentence(&program.main),
        },
    );
    notes.append(&mut main.notes);
    tally.push_all(std::mem::take(&mut main.refusals));
    items.push(Item::Function(def));
    Some(Mapped {
        program: ast::Program { items },
        notes,
    })
}

fn declared_world(program: &ir::Program) -> World {
    let mut world = World {
        records: program
            .records
            .iter()
            .map(|record| {
                let fields = record
                    .fields
                    .iter()
                    .map(|(f, k)| (f.clone(), Ty::of_kind(k)))
                    .collect();
                (record.name.clone(), fields)
            })
            .collect(),
        choices: program
            .choices
            .iter()
            .map(|choice| {
                let options = choice
                    .options
                    .iter()
                    .map(|(o, ks)| (o.clone(), ks.iter().map(Ty::of_kind).collect()))
                    .collect();
                (choice.name.clone(), options)
            })
            .collect(),
        kind_words: program.kind_words.clone(),
        constants: program
            .constants
            .iter()
            .map(|c| (c.name.clone(), literal_ty(&c.value)))
            .collect(),
        adjectives: program
            .adjectives
            .iter()
            .map(|a| (a.name.clone(), Ty::of_kind(&a.kind)))
            .collect(),
        procs: program
            .procedures
            .iter()
            .map(|p| (p.name.clone(), declared_sig(p)))
            .collect(),
        uses_arguments: uses_arguments(&program.main),
        ..World::default()
    };
    world.main.giving = program.gives_back.as_ref().map(|(_, k)| Ty::of_kind(k));
    world.helper = first_reader_of(program).map(|first_reader| {
        let k = smallest(0, &names_in(program), &["answer", "line"]);
        Helper {
            name: format!("answer_{k}"),
            line: format!("line_{k}"),
            first_reader,
        }
    });
    world
}

fn declared_sig(procedure: &ir::Procedure) -> Sig {
    Sig {
        params: procedure
            .params
            .iter()
            .map(|p| (p.name.clone(), Ty::of_kind(&p.kind), param_mode(p)))
            .collect(),
        giving: procedure.giving.as_ref().map(Ty::of_kind),
        propagates: false,
        handles: Handles::default(),
    }
}

fn param_mode(param: &ir::Param) -> Mode {
    if param.changed {
        Mode::Inout
    } else if param.taken {
        Mode::Sink
    } else {
        Mode::Read
    }
}

fn names_a_failure(giving: &Option<Ty>) -> bool {
    giving.as_ref().is_some_and(|g| matches!(g, Ty::Res(..)))
}

fn settle_propagation(
    world: &mut World,
    program: &ir::Program,
    text: &Text,
) -> (HashMap<String, Facts>, Facts) {
    loop {
        let facts: HashMap<String, Facts> = program
            .procedures
            .iter()
            .map(|procedure| {
                let f = Mapper::for_procedure(world, text, &procedure.name)
                    .facts(&procedure.params, &procedure.body);
                (procedure.name.clone(), f)
            })
            .collect();
        let main_facts = Mapper::for_main(world, text).facts(&[], &program.main);
        let mut changed = false;
        for (name, f) in &facts {
            let sig = world.procs.get_mut(name).expect("signature");
            if f.io_failing && !names_a_failure(&sig.giving) && !sig.propagates {
                sig.propagates = true;
                changed = true;
            }
        }
        if main_facts.io_failing && world.main.giving.is_none() && !world.main.propagates {
            world.main.propagates = true;
            changed = true;
        }
        if !changed {
            return (facts, main_facts);
        }
    }
}

fn spread_handles(world: &mut World, facts: &HashMap<String, Facts>, main_facts: &Facts) {
    let mut handles: HashMap<String, Handles> =
        facts.iter().map(|(n, f)| (n.clone(), f.handles)).collect();
    handles.insert("main".to_string(), main_facts.handles);
    let mut callees: HashMap<String, BTreeSet<String>> = facts
        .iter()
        .map(|(n, f)| (n.clone(), f.callees.clone()))
        .collect();
    callees.insert("main".to_string(), main_facts.callees.clone());
    while grow_handles(&mut handles, &callees) {}
    for (proc_name, h) in &handles {
        if proc_name == "main" {
            world.main.handles = *h;
        } else if let Some(sig) = world.procs.get_mut(proc_name) {
            sig.handles = *h;
        }
    }
    world.uses_arguments |= main_facts.main_list || facts.values().any(|f| f.main_list);
}

fn grow_handles(
    handles: &mut HashMap<String, Handles>,
    callees: &HashMap<String, BTreeSet<String>>,
) -> bool {
    let mut grew = false;
    for (caller, called) in callees {
        let total = called
            .iter()
            .filter_map(|callee| handles.get(callee))
            .fold(handles[caller], |total, h| total.union(*h));
        if total != handles[caller] {
            handles.insert(caller.clone(), total);
            grew = true;
        }
    }
    grew
}

fn kind_items(program: &ir::Program) -> Vec<Item> {
    let choices = program.choices.iter().map(|choice| {
        let span = sentence_span(choice.sentence);
        Item::Enum(EnumDef {
            name: ident(&choice.name, span),
            variants: choice
                .options
                .iter()
                .map(|(o, ks)| VariantDef {
                    name: ident(o, span),
                    payload: ks.iter().map(|k| Ty::of_kind(k).written(span)).collect(),
                    span,
                })
                .collect(),
            span,
        })
    });
    let records = program.records.iter().map(|record| {
        let span = sentence_span(record.sentence);
        Item::Struct(StructDef {
            name: ident(&record.name, span),
            fields: record
                .fields
                .iter()
                .map(|(f, k)| (ident(f, span), Ty::of_kind(k).written(span)))
                .collect(),
            span,
        })
    });
    choices.chain(records).collect()
}

fn constant_item(world: &World, text: &Text, constant: &ir::Constant, noted: &mut u32) -> Item {
    let span = sentence_span(constant.sentence);
    let mut mapper = Mapper::for_values(world, text).noting_from(*noted);
    mapper.sentence = constant.sentence;
    let (value, _) = mapper.val(&constant.value);
    *noted = mapper.noted;
    Item::Const(ast::ConstDef {
        mutable: false,
        name: ident(&constant.name, span),
        value,
        span,
    })
}

fn helper_item(world: &World) -> Option<Item> {
    let helper = world.helper.as_ref()?;
    Some(Item::Function(helper_fn(
        &helper.name,
        &helper.line,
        sentence_span(helper.first_reader),
    )))
}

fn first_reader_of(program: &ir::Program) -> Option<usize> {
    std::iter::once(&program.main)
        .chain(program.procedures.iter().map(|p| &p.body))
        .filter_map(|body| first_reader(body))
        .min()
}

fn first_reader(body: &[Node]) -> Option<usize> {
    for node in body {
        if matches!(node.stmt, Stmt::Ask { .. } | Stmt::ReadLine { .. }) {
            return Some(node.sentence);
        }
        let mut found = None;
        crate::program::for_each_body(&node.stmt, &mut |b| {
            if found.is_none() {
                found = first_reader(b);
            }
        });
        if found.is_some() {
            return found;
        }
    }
    None
}

fn uses_arguments(body: &[Node]) -> bool {
    body.iter().any(|node| {
        let mut found = false;
        crate::program::visit_vals(&node.stmt, &mut |v| found |= matches!(v, Val::Arguments));
        crate::program::for_each_body(&node.stmt, &mut |b| found |= uses_arguments(b));
        found
    })
}

fn literal_ty(value: &Val) -> Ty {
    match value {
        Val::Int(_) => Ty::Int,
        Val::Float(_) => Ty::Float,
        Val::Text(_) => Ty::Str,
        Val::Bool(_) => Ty::Bool,
        _ => Ty::Unknown,
    }
}

pub(crate) fn is_exact_helper(f: &FnDef, program: &ast::Program) -> bool {
    let Some(k) = f
        .name
        .text
        .strip_prefix("answer_")
        .and_then(|k| k.parse::<u32>().ok())
    else {
        return false;
    };
    if f.name.text != format!("answer_{k}") {
        return false;
    }
    let alone = |function: FnDef| {
        pappaya_syntax::render(&ast::Program {
            items: vec![Item::Function(function)],
        })
    };
    if alone(f.clone()) != alone(helper_fn(&f.name.text, &format!("line_{k}"), f.span)) {
        return false;
    }
    let others: ast::Program = ast::Program {
        items: program
            .items
            .iter()
            .filter(|item| !matches!(item, Item::Function(g) if g.name.text == f.name.text))
            .cloned()
            .collect(),
    };
    let taken: HashSet<String> = pappaya_syntax::lexer::lex(&pappaya_syntax::render(&others))
        .map(|tokens| {
            tokens
                .windows(2)
                .filter_map(|pair| match (&pair[0].tok, &pair[1].tok) {
                    (Tok::Ident(text), Tok::LParen) if *text == f.name.text => None,
                    (Tok::Ident(text), _) => Some(text.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    smallest(0, &taken, &["answer", "line"]) == k
}

fn helper_fn(helper: &str, line: &str, span: Span) -> FnDef {
    let read = expr(
        ExprKind::Try(Box::new(call(
            "read_line",
            vec![arg(name("in_0", span))],
            span,
        ))),
        span,
    );
    let no_line = expr(
        ExprKind::Variant {
            choice: ident("IoError", span),
            option: ident("Failed", span),
            args: vec![lit(Lit::Str("standard input".to_string()), span)],
        },
        span,
    );
    let line_case = ast::Case {
        pattern: Pattern::Wrapped {
            wrapper: Wrapper::Some,
            bind: Some(ident(line, span)),
            span,
        },
        body: returning(wrap_ok(name(line, span), span), span),
        span,
    };
    let none_case = ast::Case {
        pattern: Pattern::None(span),
        body: returning(wrapped(Wrapper::Err, no_line, span), span),
        span,
    };
    let matched = ast::StmtKind::Match {
        scrutinee: read,
        cases: vec![line_case, none_case],
    };
    FnDef {
        name: ident(helper, span),
        params: vec![ast::Param {
            mode: Mode::Read,
            name: ident("in_0", span),
            ty: ast::TypeExpr {
                name: ident("Stdin", span),
                args: Vec::new(),
                span,
            },
            span,
        }],
        ret: Some(io_result(Ty::Str).written(span)),
        body: block(vec![stmt(matched, span)], span),
        span,
    }
}

fn returning(value: Expr, span: Span) -> Block {
    block(vec![stmt(ast::StmtKind::Return(Some(value)), span)], span)
}

fn let_stmt(mutable: bool, local: &str, value: Expr, span: Span) -> ast::Stmt {
    stmt(
        ast::StmtKind::Let {
            keyword: span,
            mutable,
            name: ident(local, span),
            ty: None,
            value,
        },
        span,
    )
}

fn binary(op: BinOp, left: Expr, right: Expr, span: Span) -> Expr {
    expr(
        ExprKind::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        span,
    )
}

fn assigning(target: &str, value: Expr, span: Span) -> Block {
    let assign = ast::StmtKind::Assign {
        target: name(target, span),
        value,
    };
    block(vec![stmt(assign, span)], span)
}

fn count_step(next: &str, last: &str, going: &str, span: Span) -> ast::Stmt {
    let at_last = binary(
        BinOp::Equality(Equality::Eq),
        name(next, span),
        name(last, span),
        span,
    );
    let one_on = binary(
        BinOp::Arith(Arith::Add),
        name(next, span),
        lit(Lit::Int(1), span),
        span,
    );
    stmt(
        ast::StmtKind::If {
            arms: vec![(at_last, assigning(going, lit(Lit::Bool(false), span), span))],
            otherwise: Some(assigning(next, one_on, span)),
        },
        span,
    )
}

struct HandleNames {
    stdin: String,
    stdout: String,
    stderr: String,
    fs: String,
    args: String,
}

struct Mapper<'w> {
    world: &'w World,
    text: &'w Text,
    in_main: bool,
    sig: Sig,
    scopes: Vec<HashMap<String, Ty>>,
    result: Ty,
    names: HandleNames,
    written: HashSet<String>,
    made: HashSet<String>,
    facts: Facts,
    refusals: Vec<Refusal>,
    sentence: usize,
    reads_written_kinds: bool,
    kept_by_let: Option<bool>,
    notes: Vec<(u32, Note)>,
    held: Vec<Held>,
    noted: u32,
}

impl<'w> Mapper<'w> {
    fn for_main(world: &'w World, text: &'w Text) -> Mapper<'w> {
        Mapper::new(world, text, true, world.main.clone())
    }

    fn for_procedure(world: &'w World, text: &'w Text, name: &str) -> Mapper<'w> {
        Mapper::new(world, text, false, world.sig(name))
    }

    fn for_values(world: &'w World, text: &'w Text) -> Mapper<'w> {
        Mapper::new(world, text, false, Sig::default())
    }

    fn new(world: &'w World, text: &'w Text, in_main: bool, sig: Sig) -> Mapper<'w> {
        Mapper {
            world,
            text,
            in_main,
            result: sig.result(),
            sig,
            scopes: vec![HashMap::new()],
            names: HandleNames {
                stdin: "in_0".to_string(),
                stdout: "out_0".to_string(),
                stderr: "err_0".to_string(),
                fs: "fs_0".to_string(),
                args: "args_0".to_string(),
            },
            written: HashSet::new(),
            made: HashSet::new(),
            facts: Facts::default(),
            refusals: Vec::new(),
            sentence: 0,
            reads_written_kinds: true,
            kept_by_let: None,
            notes: Vec::new(),
            held: Vec::new(),
            noted: 0,
        }
    }

    fn span(&self) -> Span {
        sentence_span(self.sentence)
    }

    fn noting_from(mut self, noted: u32) -> Mapper<'w> {
        self.noted = noted;
        self
    }

    fn noted_span(&mut self) -> Span {
        self.noted += 1;
        Span {
            origin: self.noted,
            node: 0,
            ..self.span()
        }
    }

    fn refuse(&mut self, code: GCode, message: &str) {
        self.refuse_trying(code, message, Vec::new());
    }

    fn refuse_at(&mut self, code: GCode, message: &str, WrittenAt(written): WrittenAt) {
        let sentence = &self.text.sentences[self.sentence];
        let blamed = written.and_then(|(from, to)| Blamed::tokens(sentence, from, to));
        self.refusals
            .push(Refusal::at_sentence(code, sentence, message).blaming(blamed));
    }

    fn refuse_trying(&mut self, code: GCode, message: &str, candidates: Vec<Candidate>) {
        let sentence = &self.text.sentences[self.sentence];
        self.refusals
            .push(Refusal::at_sentence(code, sentence, message).trying(candidates));
    }

    fn written_empty_list(&mut self, kind: &KindIr, expected: &Ty) -> (Expr, Ty) {
        if !self.reads_written_kinds {
            let empty = expr(ExprKind::List(Vec::new()), self.span());
            return (empty, Ty::List(Box::new(Ty::Unknown)));
        }
        let written = Ty::List(Box::new(Ty::of_kind(kind)));
        let said = format!(
            "an empty list of {}",
            written.item().plural_said(&self.world.kind_words)
        );
        let span = self.unkept(&said);
        let empty = expr(ExprKind::List(Vec::new()), span);
        if matches!(expected, Ty::List(_)) && !expected.same(&written) {
            let words = &self.world.kind_words;
            let message = format!(
                "an empty list of {} is given where a list of {} is wanted",
                written.item().plural_said(words),
                expected.item().plural_said(words)
            );
            self.refuse(GCode::G0009, &message);
        }
        (empty, written)
    }

    fn unkept(&mut self, said: &str) -> Span {
        self.unkept_message(format!(
            "nothing here keeps the kind of {said}: only a name made with it or a place that wants a declared kind keeps it"
        ))
    }

    fn unkept_message(&mut self, message: String) -> Span {
        if let Some(needed) = &mut self.kept_by_let {
            *needed = true;
        }
        let span = self.noted_span();
        self.notes.push((span.origin, Note::Unkept(message)));
        span
    }

    fn unkept_at(&self, origin: u32) -> Option<String> {
        self.notes.iter().find_map(|(at, note)| match note {
            Note::Unkept(message) if *at == origin => Some(message.clone()),
            _ => None,
        })
    }

    fn holding_span(&mut self, holder: Holder, inside: u32) -> Span {
        let Some(message) = self.unkept_at(inside) else {
            return self.span();
        };
        let span = self.unkept_message(message);
        self.hold(span, Shape::Wrapped(holder, Some(inside)));
        span
    }

    fn hold(&mut self, span: Span, shape: Shape) {
        self.held.push(Held {
            by: span.origin,
            shape,
        });
    }

    fn shape_of(&self, origin: u32) -> Option<Shape> {
        self.held
            .iter()
            .find(|held| held.by == origin)
            .map(|held| held.shape.clone())
    }

    fn shared(&mut self, inside: &[Option<u32>]) -> Option<Span> {
        let inside: Vec<u32> = inside.iter().copied().collect::<Option<_>>()?;
        let messages: Vec<String> = inside
            .iter()
            .map(|at| self.unkept_at(*at))
            .collect::<Option<_>>()?;
        let message = messages.first()?.clone();
        if messages.iter().any(|other| *other != message) {
            return None;
        }
        let shapes: Option<Vec<Shape>> = inside.iter().map(|at| self.shape_of(*at)).collect();
        let span = self.unkept_message(message);
        if let Some(shape) = shapes.and_then(|shapes| self.shared_shape(&shapes)) {
            self.hold(span, shape);
        }
        Some(span)
    }

    fn shared_shape(&mut self, shapes: &[Shape]) -> Option<Shape> {
        match shapes.first()? {
            Shape::Wrapped(holder, _) => {
                let holder = *holder;
                let inside: Vec<Option<u32>> = shapes
                    .iter()
                    .map(|shape| match shape {
                        Shape::Wrapped(by, inside) if *by == holder => Some(*inside),
                        _ => None,
                    })
                    .collect::<Option<_>>()?;
                let shared = self.shared(&inside).map(|span| span.origin);
                Some(Shape::Wrapped(holder, shared))
            }
            Shape::List(_) => {
                let lists: Vec<Vec<Option<u32>>> = shapes
                    .iter()
                    .map(|shape| match shape {
                        Shape::List(items) => Some(items.clone()),
                        Shape::Wrapped(..) => None,
                    })
                    .collect::<Option<_>>()?;
                let longest = lists.iter().map(Vec::len).max()?;
                let mut items = Vec::with_capacity(longest);
                for position in 0..longest {
                    let at: Vec<Option<u32>> = lists
                        .iter()
                        .map(|list| list.get(position).copied().flatten())
                        .collect();
                    items.push(self.shared(&at).map(|span| span.origin));
                }
                Some(Shape::List(items))
            }
        }
    }

    fn item_span(&mut self, list: &Expr, position: &Val) -> Span {
        let chosen = match (self.shape_of(list.span.origin), known_position(position)) {
            (Some(Shape::List(items)), Some(at)) => {
                let item = usize::try_from(at).ok().and_then(|at| items.get(at));
                vec![item.copied().flatten()]
            }
            (Some(Shape::List(items)), None) => items,
            _ => Vec::new(),
        };
        self.shared(&chosen).unwrap_or_else(|| self.span())
    }

    fn success_span(&mut self, outcome: &Expr) -> Span {
        let chosen = match self.shape_of(outcome.span.origin) {
            Some(Shape::Wrapped(Holder::Success, inside)) => vec![inside],
            _ => Vec::new(),
        };
        self.shared(&chosen).unwrap_or_else(|| self.span())
    }

    fn kind_of(&mut self, value: &Val, reads_written_kinds: bool) -> Ty {
        let refusals = self.refusals.len();
        let facts = self.facts.clone();
        let made = self.made.clone();
        let reads = self.reads_written_kinds;
        let kept_by_let = self.kept_by_let;
        let notes = self.notes.len();
        let held = self.held.len();
        self.reads_written_kinds = reads && reads_written_kinds;
        let (_, ty) = self.val(value);
        self.reads_written_kinds = reads;
        self.kept_by_let = kept_by_let;
        self.notes.truncate(notes);
        self.held.truncate(held);
        self.refusals.truncate(refusals);
        self.facts = facts;
        self.made = made;
        ty
    }

    fn shared_kind<'v>(&mut self, values: impl Iterator<Item = &'v Val> + Clone, wanted: Ty) -> Ty {
        let mut kind = wanted;
        for reads_written_kinds in [false, true] {
            for value in values.clone() {
                let found = self.kind_of(value, reads_written_kinds);
                kind = kind.merge(found);
            }
        }
        kind
    }

    fn refuse_unchangeable(&mut self, what: Unchangeable) {
        let sentence = &self.text.sentences[self.sentence];
        let explained = Explained {
            message: format!("{} cannot change", what.said()),
        };
        self.refusals.push(Refusal::core(
            Code::ImmutableAssignment,
            sentence,
            explained,
        ));
    }

    fn declare(&mut self, local: &str, ty: Ty) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(local.to_string(), ty);
        }
    }

    fn lookup(&self, local: &str) -> Ty {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.get(local).cloned())
            .unwrap_or(Ty::Unknown)
    }

    fn nested<T>(&mut self, work: impl FnOnce(&mut Self) -> T) -> T {
        self.scopes.push(HashMap::new());
        let out = work(self);
        self.scopes.pop();
        out
    }

    fn handle_name(&self, stem: &str) -> String {
        let k = smallest(0, &self.written, &[stem]);
        format!("{stem}_{k}")
    }

    fn prepare(&mut self, params: &[ir::Param], body: &[Node]) {
        self.written = function_names(params, body);
        self.names = HandleNames {
            stdin: self.handle_name("in"),
            stdout: self.handle_name("out"),
            stderr: self.handle_name("err"),
            fs: self.handle_name("fs"),
            args: self.handle_name("args"),
        };
        for (param, ty, _) in self.sig.clone().params {
            self.declare(&param, ty);
        }
    }

    fn facts(mut self, params: &[ir::Param], body: &[Node]) -> Facts {
        self.prepare(params, body);
        self.list(body);
        self.facts
    }

    fn function(
        &mut self,
        name: &str,
        params: &[ir::Param],
        body: &[Node],
        placed: Placed,
    ) -> FnDef {
        self.prepare(params, body);
        let stmts = self.list(body);
        self.finish(name, stmts, placed)
    }

    fn step(&mut self, node: &Node, out: &mut Vec<ast::Stmt>) {
        let saved = self.sentence;
        self.sentence = node.sentence;
        pappaya_syntax::deep(|| self.statement(&node.stmt, out));
        self.sentence = saved;
    }

    fn finish(&mut self, name: &str, mut stmts: Vec<ast::Stmt>, placed: Placed) -> FnDef {
        let span = written_at(placed.head);
        let sig = self.sig.clone();
        let result = sig.result();
        if result.failure().is_some() && result.success() == Ty::Unit && !always_returns(&stmts) {
            let at = written_at(placed.added_return);
            let done = wrap_ok(lit(Lit::Unit, at), at);
            stmts.push(stmt(ast::StmtKind::Return(Some(done)), at));
        }
        let mut handle_params = Vec::new();
        if self.in_main && self.world.uses_arguments {
            handle_params.push(ast::Param {
                mode: Mode::Read,
                name: ident(&self.names.args, span),
                ty: Ty::List(Box::new(Ty::Str)).written(span),
                span,
            });
        }
        let h = sig.handles;
        for (used, handle_name, ty) in [
            (h.stdin, &self.names.stdin, "Stdin"),
            (h.stdout, &self.names.stdout, "Stdout"),
            (h.stderr, &self.names.stderr, "Stderr"),
            (h.fs, &self.names.fs, "Fs"),
        ] {
            if used {
                handle_params.push(ast::Param {
                    mode: Mode::Read,
                    name: ident(handle_name, span),
                    ty: ast::TypeExpr {
                        name: ident(ty, span),
                        args: Vec::new(),
                        span,
                    },
                    span,
                });
            }
        }
        for (param, ty, mode) in &sig.params {
            handle_params.push(ast::Param {
                mode: *mode,
                name: ident(param, span),
                ty: ty.written(span),
                span,
            });
        }
        let ret = match result {
            Ty::Unit => None,
            other => Some(other.written(written_at(placed.gives_back))),
        };
        FnDef {
            name: ident(name, span),
            params: handle_params,
            ret,
            body: block(stmts, span),
            span,
        }
    }

    fn adjective_item(&mut self, adjective: &ir::Adjective) -> Item {
        let span = sentence_span(adjective.sentence);
        self.sentence = adjective.sentence;
        self.declare("it", Ty::of_kind(&adjective.kind));
        let value = self.cond(&adjective.cond);
        Item::Function(FnDef {
            name: ident(&adjective.name, span),
            params: vec![ast::Param {
                mode: Mode::Read,
                name: ident("it", span),
                ty: Ty::of_kind(&adjective.kind).written(span),
                span,
            }],
            ret: Some(Ty::Bool.written(span)),
            body: block(vec![stmt(ast::StmtKind::Return(Some(value)), span)], span),
            span,
        })
    }

    fn list(&mut self, body: &[Node]) -> Vec<ast::Stmt> {
        let mut out = Vec::new();
        for node in body {
            self.step(node, &mut out);
        }
        out
    }

    fn body(&mut self, body: &[Node]) -> Block {
        let span = self.span();
        let stmts = self.nested(|m| m.list(body));
        block(stmts, span)
    }

    fn made_k(&mut self, stems: &[&str]) -> u32 {
        let mut taken = self.written.clone();
        taken.extend(self.made.iter().cloned());
        let k = smallest(1, &taken, stems);
        for stem in stems {
            self.made.insert(format!("{stem}_{k}"));
        }
        k
    }

    fn passes_on_failure_of(&mut self, proc: &ProcRef) {
        if let ProcRef::User(callee) = proc
            && self.world.sig(callee).propagates
        {
            self.facts.io_failing = true;
        }
    }

    fn may_fail_with(&self, ty: &Ty) -> bool {
        match (self.result.failure(), ty.failure()) {
            (Some(mine), Some(theirs)) => mine.same(theirs) && theirs.known(),
            _ => false,
        }
    }

    fn give_back_allowed(&self) -> bool {
        let sig = &self.sig;
        if self.in_main {
            sig.giving.is_some()
        } else {
            sig.giving.is_some() || sig.propagates
        }
    }

    fn stop_allowed(&self) -> bool {
        match &self.sig.giving {
            None => true,
            Some(Ty::Res(ok, _)) => **ok == Ty::Unit,
            Some(_) => false,
        }
    }

    fn statement(&mut self, s: &Stmt, out: &mut Vec<ast::Stmt>) {
        let span = self.span();
        let single = match s {
            Stmt::Let {
                mutable,
                name: local,
                kind,
                value,
            } => self.let_statement(*mutable, &local.strict, kind.as_ref(), value),
            Stmt::NumberOr {
                mutable,
                name: local,
                kind,
                text,
                fallback,
            } => {
                let kind = kind.as_ref().map(Ty::of_kind);
                self.number_or(*mutable, &local.strict, kind, text, fallback, out);
                None
            }
            Stmt::Set { place, value } => self.set_statement(place, value),
            Stmt::Add { value, place } => {
                self.add(value, place, out);
                None
            }
            Stmt::ForEach { item, list, body } => Some(self.for_each(&item.strict, list, body)),
            Stmt::Count {
                counter,
                from,
                to,
                body,
            } => {
                self.count(&counter.strict, from, to, body, out);
                None
            }
            Stmt::While { cond, body } => Some(ast::StmtKind::While {
                cond: self.cond(cond),
                body: self.body(body),
            }),
            Stmt::If {
                arms, otherwise, ..
            } => Some(self.if_statement(arms, otherwise.as_ref())),
            Stmt::Depending { value, cases } => Some(self.depending(value, cases)),
            Stmt::Call { proc, args } => self.call_statement(proc, args),
            Stmt::WorkOut(value) => Some(ast::StmtKind::Expr(self.val(value).0)),
            Stmt::Stop => self.stop(),
            Stmt::GiveBack {
                value,
                bracketed_failure,
            } => self.give_back(value, *bracketed_failure),
            Stmt::DoNothing => None,
            Stmt::Say {
                value,
                error,
                no_end,
            } => Some(ast::StmtKind::Expr(self.say(value, *error, *no_end))),
            Stmt::Ask {
                prompt,
                name: local,
            } => {
                let printed = self.say(&Val::Text(prompt.clone()), false, false);
                out.push(stmt(ast::StmtKind::Expr(printed), span));
                self.read_line(&local.strict, out);
                None
            }
            Stmt::ReadLine { name: local } => {
                self.read_line(&local.strict, out);
                None
            }
            Stmt::ReadRest { name: local } => {
                self.read_rest(&local.strict, out);
                None
            }
            Stmt::ReadFile { file, name: local } => {
                self.read_file(file, &local.strict, out);
                None
            }
            Stmt::WriteFile { value, file } => Some(self.write_file(value, file)),
            Stmt::RenameFile { from, to } => Some(self.rename_file(from, to)),
        };
        if let Some(kind) = single {
            out.push(stmt(kind, span));
        }
    }

    fn let_statement(
        &mut self,
        mutable: bool,
        local: &str,
        kind: Option<&KindIr>,
        value: &Val,
    ) -> Option<ast::StmtKind> {
        let span = self.span();
        let expected = kind.map(Ty::of_kind);
        let kept_by_let = self.kept_by_let.replace(false);
        let (mapped, ty) = self.val_expecting(value, expected.as_ref());
        let needed = std::mem::replace(&mut self.kept_by_let, kept_by_let) == Some(true);
        let written = match (&expected, value) {
            (Some(k), _) => Some(k.clone()),
            (None, Val::EmptyList(Some(k))) => Some(Ty::List(Box::new(Ty::of_kind(k)))),
            (None, _) if needed && ty.complete() => Some(ty.clone()),
            _ => None,
        };
        self.declare(local, written.clone().unwrap_or(ty));
        Some(ast::StmtKind::Let {
            keyword: span,
            mutable,
            name: ident(local, span),
            ty: written.map(|t| t.written(span)),
            value: mapped,
        })
    }

    fn set_statement(&mut self, place: &Val, value: &Val) -> Option<ast::StmtKind> {
        if let Some(what) = unchangeable(place) {
            self.refuse_unchangeable(what);
            return None;
        }
        let (target, target_ty) = self.val(place);
        let (value, _) = self.val_expecting(value, Some(&target_ty));
        Some(ast::StmtKind::Assign { target, value })
    }

    fn for_each(&mut self, item: &str, list: &Val, body: &[Node]) -> ast::StmtKind {
        let span = self.span();
        let (iter, ty) = self.val(list);
        let body = self.nested(|m| {
            m.declare(item, ty.item());
            m.body(body)
        });
        ast::StmtKind::For {
            var: ident(item, span),
            iter,
            body,
        }
    }

    fn if_statement(
        &mut self,
        arms: &[ir::Arm],
        otherwise: Option<&(usize, Vec<Node>)>,
    ) -> ast::StmtKind {
        let mut mapped = Vec::new();
        for arm in arms {
            self.sentence = arm.sentence;
            let cond = self.cond(&arm.cond);
            let body = self.body(&arm.body);
            mapped.push((cond, body));
        }
        let otherwise = otherwise.map(|(sentence, body)| {
            self.sentence = *sentence;
            self.body(body)
        });
        self.sentence = arms.first().map_or(self.sentence, |a| a.sentence);
        ast::StmtKind::If {
            arms: mapped,
            otherwise,
        }
    }

    fn depending(&mut self, value: &Val, cases: &[ir::Case]) -> ast::StmtKind {
        let (scrutinee, ty) = self.val(value);
        let mut mapped = Vec::new();
        for case in cases {
            self.sentence = case.sentence;
            let span = self.span();
            let (pattern, binds) = self.pattern(&case.pattern, &ty);
            let body = self.nested(|m| {
                for (bind, bind_ty) in binds {
                    m.declare(&bind, bind_ty);
                }
                m.body(&case.body)
            });
            mapped.push(ast::Case {
                pattern,
                body,
                span,
            });
        }
        ast::StmtKind::Match {
            scrutinee,
            cases: mapped,
        }
    }

    fn call_statement(&mut self, proc: &ProcRef, args: &[Val]) -> Option<ast::StmtKind> {
        let span = self.span();
        let (value, ty) = self.call_value(proc, args, &Ty::Unknown);
        self.passes_on_failure_of(proc);
        let user = matches!(proc, ProcRef::User(_));
        if user && ty.failure().is_some() && !self.may_fail_with(&ty) {
            self.refuse(
                GCode::G0009,
                "this call would drop the procedure's failure unseen",
            );
            return None;
        }
        let value = if user && self.may_fail_with(&ty) {
            expr(ExprKind::Try(Box::new(value)), span)
        } else {
            value
        };
        Some(ast::StmtKind::Expr(value))
    }

    fn stop(&mut self) -> Option<ast::StmtKind> {
        let span = self.span();
        if !self.stop_allowed() {
            self.refuse(
                GCode::G0007,
                "Stop ends only where nothing is given back, and this procedure gives back a value",
            );
            return None;
        }
        let value = self
            .result
            .failure()
            .map(|_| wrap_ok(lit(Lit::Unit, span), span));
        Some(ast::StmtKind::Return(value))
    }

    fn give_back(&mut self, value: &Val, bracketed_failure: bool) -> Option<ast::StmtKind> {
        if !self.give_back_allowed() {
            self.refuse(
                GCode::G0007,
                "Give back belongs only in a procedure that gives a kind, or in a program that gives back a kind, and this one gives back nothing",
            );
            return None;
        }
        if bracketed_failure {
            let sentence = &self.text.sentences[self.sentence];
            let candidates = crate::fix::put_in_the_run(
                sentence,
                BACK_BEFORE_A_BRACKETED_FAILURE,
                1,
                "success with",
            );
            self.refuse_trying(GCode::G0003, BRACKETED_FAILURE, candidates);
            return None;
        }
        let value = self.given_back(value);
        Some(ast::StmtKind::Return(Some(value)))
    }

    fn given_back(&mut self, value: &Val) -> Expr {
        let span = self.span();
        let result = self.result.clone();
        let inner_result = matches!(&result, Ty::Res(ok, _) if matches!(**ok, Ty::Res(..)));
        let passes_on = passes_failure_on(value);
        let expected = match &result {
            Ty::Res(ok, _)
                if !passes_on
                    && !matches!(value, Val::Failure(_))
                    && (inner_result || !matches!(value, Val::Success(_))) =>
            {
                (**ok).clone()
            }
            other => other.clone(),
        };
        let (mapped, ty) = self.val_expecting(value, Some(&expected));
        let wrap = match &result {
            Ty::Res(..) if passes_on => false,
            Ty::Res(ok, _) => match value {
                Val::Failure(_) => false,
                Val::Success(_) => inner_result,
                _ => !matches!(ty, Ty::Res(..)) || inner_result && ty.same(ok),
            },
            _ => false,
        };
        if wrap { wrap_ok(mapped, span) } else { mapped }
    }

    fn read_rest(&mut self, local: &str, out: &mut Vec<ast::Stmt>) {
        let span = self.span();
        self.facts.io_failing = true;
        self.facts.handles.stdin = true;
        let value = call("read_all", vec![arg(name(&self.names.stdin, span))], span);
        self.let_try(local, value, Ty::Str, out);
    }

    fn read_file(&mut self, file: &Val, local: &str, out: &mut Vec<ast::Stmt>) {
        let span = self.span();
        self.facts.io_failing = true;
        self.facts.handles.fs = true;
        let (file, _) = self.val(file);
        let value = call(
            "read_file",
            vec![arg(name(&self.names.fs, span)), arg(file)],
            span,
        );
        self.let_try(local, value, Ty::Str, out);
    }

    fn write_file(&mut self, value: &Val, file: &Val) -> ast::StmtKind {
        let span = self.span();
        self.facts.io_failing = true;
        self.facts.handles.fs = true;
        let (file, _) = self.val(file);
        let (value, _) = self.val(value);
        let written = call(
            "write_file",
            vec![arg(name(&self.names.fs, span)), arg(file), arg(value)],
            span,
        );
        ast::StmtKind::Expr(expr(ExprKind::Try(Box::new(written)), span))
    }

    fn rename_file(&mut self, from: &Val, to: &Val) -> ast::StmtKind {
        let span = self.span();
        self.facts.io_failing = true;
        let renamed = self.renaming(from, to);
        ast::StmtKind::Expr(expr(ExprKind::Try(Box::new(renamed)), span))
    }

    fn renaming(&mut self, from: &Val, to: &Val) -> Expr {
        let span = self.span();
        self.facts.handles.fs = true;
        let (from, _) = self.val(from);
        let (to, _) = self.val(to);
        call(
            "rename_file",
            vec![arg(name(&self.names.fs, span)), arg(from), arg(to)],
            span,
        )
    }

    fn let_try(&mut self, local: &str, value: Expr, ty: Ty, out: &mut Vec<ast::Stmt>) {
        let span = self.span();
        self.declare(local, ty);
        out.push(stmt(
            ast::StmtKind::Let {
                keyword: span,
                mutable: false,
                name: ident(local, span),
                ty: None,
                value: expr(ExprKind::Try(Box::new(value)), span),
            },
            span,
        ));
    }

    fn read_line(&mut self, local: &str, out: &mut Vec<ast::Stmt>) {
        let span = self.span();
        self.facts.io_failing = true;
        self.facts.handles.stdin = true;
        let helper = self
            .world
            .helper
            .as_ref()
            .map_or("answer_0".to_string(), |h| h.name.clone());
        let value = call(&helper, vec![arg(name(&self.names.stdin, span))], span);
        self.let_try(local, value, Ty::Str, out);
    }

    fn say(&mut self, value: &Val, error: bool, no_end: bool) -> Expr {
        let span = self.span();
        let (mapped, ty) = self.val(value);
        let mapped = if ty == Ty::Int {
            call("to_string", vec![arg(mapped)], span)
        } else {
            mapped
        };
        let handle = if error {
            self.facts.handles.stderr = true;
            self.names.stderr.clone()
        } else {
            self.facts.handles.stdout = true;
            self.names.stdout.clone()
        };
        let function = if no_end { "write" } else { "print" };
        call(function, vec![arg(name(&handle, span)), arg(mapped)], span)
    }

    fn number_or(
        &mut self,
        mutable: bool,
        local: &str,
        kind: Option<Ty>,
        text: &Val,
        fallback: &Val,
        out: &mut Vec<ast::Stmt>,
    ) {
        let span = self.span();
        let k = self.made_k(&["number", "found"]);
        let number = format!("number_{k}");
        let found = format!("found_{k}");
        out.push(stmt(
            ast::StmtKind::Let {
                keyword: span,
                mutable: true,
                name: ident(&number, span),
                ty: None,
                value: lit(Lit::Int(0), span),
            },
            span,
        ));
        self.declare(&number, Ty::Int);
        let (text, _) = self.val(text);
        let assign = |value: Expr| {
            block(
                vec![stmt(
                    ast::StmtKind::Assign {
                        target: name(&number, span),
                        value,
                    },
                    span,
                )],
                span,
            )
        };
        let fallback = self.nested(|m| m.val(fallback).0);
        out.push(stmt(
            ast::StmtKind::Match {
                scrutinee: call("parse_int", vec![arg(text)], span),
                cases: vec![
                    ast::Case {
                        pattern: Pattern::Wrapped {
                            wrapper: Wrapper::Some,
                            bind: Some(ident(&found, span)),
                            span,
                        },
                        body: assign(name(&found, span)),
                        span,
                    },
                    ast::Case {
                        pattern: Pattern::None(span),
                        body: assign(fallback),
                        span,
                    },
                ],
            },
            span,
        ));
        self.declare(local, kind.clone().unwrap_or(Ty::Int));
        out.push(stmt(
            ast::StmtKind::Let {
                keyword: span,
                mutable,
                name: ident(local, span),
                ty: kind.map(|k| k.written(span)),
                value: name(&number, span),
            },
            span,
        ));
    }

    fn count(
        &mut self,
        counter: &str,
        from: &Val,
        to: &Val,
        body: &[Node],
        out: &mut Vec<ast::Stmt>,
    ) {
        let span = self.span();
        let k = self.made_k(&["next", "last", "going"]);
        let next = format!("next_{k}");
        let last = format!("last_{k}");
        let going = format!("going_{k}");
        let (from, from_ty) = self.val(from);
        let (to, _) = self.val(to);
        let at_or_before = binary(
            BinOp::Compare(Compare::Le),
            name(&next, span),
            name(&last, span),
            span,
        );
        out.push(let_stmt(true, &next, from, span));
        out.push(let_stmt(false, &last, to, span));
        out.push(let_stmt(true, &going, at_or_before, span));
        self.declare(&next, Ty::Int);
        self.declare(&last, Ty::Int);
        self.declare(&going, Ty::Bool);
        let counter_ty = if from_ty.known() { from_ty } else { Ty::Int };
        let mut inner = vec![let_stmt(false, counter, name(&next, span), span)];
        inner.extend(self.nested(|m| {
            m.declare(counter, counter_ty);
            m.list(body)
        }));
        inner.push(count_step(&next, &last, &going, span));
        out.push(stmt(
            ast::StmtKind::While {
                cond: name(&going, span),
                body: block(inner, span),
            },
            span,
        ));
    }

    fn root(place: &Val) -> Option<&str> {
        match place {
            Val::Local(n) => Some(n),
            Val::Field(base, _) | Val::Item(base, _) => Self::root(base),
            _ => None,
        }
    }

    fn simple_positions(place: &Val) -> bool {
        match place {
            Val::Field(base, _) => Self::simple_positions(base),
            Val::Item(base, position) => {
                matches!(
                    **position,
                    Val::Int(_)
                        | Val::Float(_)
                        | Val::Text(_)
                        | Val::Bool(_)
                        | Val::Local(_)
                        | Val::Constant(_)
                ) && Self::simple_positions(base)
            }
            _ => true,
        }
    }

    fn add(&mut self, value: &Val, place: &Val, out: &mut Vec<ast::Stmt>) {
        let span = self.span();
        if !Self::simple_positions(place) {
            self.refuse(
                GCode::G0003,
                "each position in the place of an add is a term or a name, and this one is worked out",
            );
            return;
        }
        if let Some(what) = unchangeable(place) {
            self.refuse_unchangeable(what);
            return;
        }
        let (target, ty) = self.val(place);
        match ty {
            Ty::Str => self.refuse(
                GCode::G0009,
                "Add works on a number, a decimal or a list, not a text",
            ),
            Ty::List(item) => {
                let mut names_root = false;
                if let Some(root) = Self::root(place) {
                    let probe = ir::Node {
                        sentence: 0,
                        stmt: Stmt::WorkOut(value.clone()),
                    };
                    crate::program::visit_vals(&probe.stmt, &mut |v| {
                        names_root |= matches!(v, Val::Local(n) if n == root)
                    });
                }
                let (value, _) = self.val_expecting(value, Some(&item));
                let push = |item: Expr| {
                    call(
                        "push",
                        vec![
                            Arg {
                                mode: Mode::Inout,
                                value: target.clone(),
                                span,
                            },
                            arg(item),
                        ],
                        span,
                    )
                };
                if names_root {
                    let k = self.made_k(&["add"]);
                    let added = format!("add_{k}");
                    out.push(stmt(
                        ast::StmtKind::Let {
                            keyword: span,
                            mutable: false,
                            name: ident(&added, span),
                            ty: None,
                            value,
                        },
                        span,
                    ));
                    self.declare(&added, (*item).clone());
                    out.push(stmt(ast::StmtKind::Expr(push(name(&added, span))), span));
                } else {
                    out.push(stmt(ast::StmtKind::Expr(push(value)), span));
                }
            }
            _ => {
                let (value, _) = self.val(value);
                let sum = binary(BinOp::Arith(Arith::Add), target.clone(), value, span);
                out.push(stmt(ast::StmtKind::Assign { target, value: sum }, span));
            }
        }
    }

    fn pattern(&mut self, pattern: &Pat, ty: &Ty) -> (Pattern, Vec<(String, Ty)>) {
        let span = self.span();
        match pattern {
            Pat::Int(n) => (Pattern::Literal(Lit::Int(*n), span), Vec::new()),
            Pat::Float(f) => (Pattern::Literal(Lit::Float(*f), span), Vec::new()),
            Pat::Text(t) => (Pattern::Literal(Lit::Str(t.clone()), span), Vec::new()),
            Pat::Bool(b) => (Pattern::Literal(Lit::Bool(*b), span), Vec::new()),
            Pat::Anything => (Pattern::Wildcard(span), Vec::new()),
            Pat::NoValue => (Pattern::None(span), Vec::new()),
            Pat::Some(bind) | Pat::Success(bind) | Pat::Failure(bind) => {
                let (wrapper, inner) = match (pattern, ty) {
                    (Pat::Some(_), Ty::Opt(inner)) => (Wrapper::Some, (**inner).clone()),
                    (Pat::Some(_), _) => (Wrapper::Some, Ty::Unknown),
                    (Pat::Success(_), _) => (Wrapper::Ok, ty.success()),
                    _ => (Wrapper::Err, ty.failure().cloned().unwrap_or(Ty::Unknown)),
                };
                (
                    Pattern::Wrapped {
                        wrapper,
                        bind: bind.as_ref().map(|b| ident(&b.strict, span)),
                        span,
                    },
                    bind.iter()
                        .map(|b| (b.strict.clone(), inner.clone()))
                        .collect(),
                )
            }
            Pat::Option {
                kind,
                option,
                binds,
            } => {
                let payload = self.payload(kind, option);
                (
                    Pattern::Variant {
                        choice: ident(kind, span),
                        option: ident(option, span),
                        binds: binds
                            .iter()
                            .map(|b| b.as_ref().map(|b| ident(&b.strict, span)))
                            .collect(),
                        span,
                    },
                    binds
                        .iter()
                        .enumerate()
                        .filter_map(|(i, b)| {
                            b.as_ref().map(|b| {
                                (
                                    b.strict.clone(),
                                    payload.get(i).cloned().unwrap_or(Ty::Unknown),
                                )
                            })
                        })
                        .collect(),
                )
            }
        }
    }

    fn payload(&self, kind: &str, option: &str) -> Vec<Ty> {
        if kind == "IoError" {
            return vec![Ty::Str];
        }
        self.world
            .choices
            .get(kind)
            .and_then(|options| options.iter().find(|(o, _)| o == option))
            .map(|(_, tys)| tys.clone())
            .unwrap_or_default()
    }

    fn call_value(&mut self, proc: &ProcRef, args: &[Val], expected: &Ty) -> (Expr, Ty) {
        let span = self.span();
        match proc {
            ProcRef::Builtin(builtin) => {
                let params = pappaya_check::builtin_params(builtin).unwrap_or(&[]);
                let mut kinds = Vec::new();
                for reads_written_kinds in [false, true] {
                    let found: Vec<Ty> = args
                        .iter()
                        .map(|a| self.kind_of(a, reads_written_kinds))
                        .collect();
                    kinds.push(found);
                }
                let mut mapped = Vec::new();
                let mut tys = Vec::new();
                for (index, value) in args.iter().enumerate() {
                    let wanted = kinds
                        .iter()
                        .filter_map(|found| {
                            builtin_expects(builtin, params, index, found, expected)
                        })
                        .reduce(Ty::merge);
                    let (v, t) = self.val_expecting(value, wanted.as_ref());
                    tys.push(t);
                    mapped.push(Arg {
                        mode: params.get(index).map_or(Mode::Read, |(mode, _)| *mode),
                        value: v,
                        span,
                    });
                }
                (call(builtin, mapped, span), builtin_ty(builtin, &tys))
            }
            ProcRef::User(callee) => {
                let main_call = callee == "main";
                let sig = self.world.sig(callee);
                self.facts.callees.insert(callee.clone());
                let mut mapped = Vec::new();
                if main_call && !args.is_empty() {
                    self.facts.main_list = true;
                }
                for (used, handle) in [
                    (sig.handles.stdin, self.names.stdin.clone()),
                    (sig.handles.stdout, self.names.stdout.clone()),
                    (sig.handles.stderr, self.names.stderr.clone()),
                    (sig.handles.fs, self.names.fs.clone()),
                ] {
                    if used {
                        mapped.push(arg(name(&handle, span)));
                    }
                }
                for (index, value) in args.iter().enumerate() {
                    let (param_ty, mode) = self.world.param(callee, index);
                    let (v, _) = self.val_expecting(value, Some(&param_ty));
                    mapped.push(Arg {
                        mode,
                        value: v,
                        span,
                    });
                }
                let mapped = if main_call && !args.is_empty() {
                    let mut list = mapped.split_off(mapped.len() - args.len());
                    list.extend(mapped);
                    list
                } else {
                    mapped
                };
                (call(callee, mapped, span), sig.result())
            }
        }
    }

    fn val(&mut self, value: &Val) -> (Expr, Ty) {
        self.val_expecting(value, None)
    }

    fn val_expecting(&mut self, value: &Val, expected: Option<&Ty>) -> (Expr, Ty) {
        pappaya_syntax::deep(|| self.val_inner(value, expected))
    }

    fn val_inner(&mut self, value: &Val, expected: Option<&Ty>) -> (Expr, Ty) {
        let span = self.span();
        let expected = expected.cloned().unwrap_or(Ty::Unknown);
        match value {
            Val::Int(n) => (lit(Lit::Int(*n), span), Ty::Int),
            Val::Float(f) => (lit(Lit::Float(*f), span), Ty::Float),
            Val::Text(t) => (lit(Lit::Str(t.clone()), span), Ty::Str),
            Val::Bool(b) => (lit(Lit::Bool(*b), span), Ty::Bool),
            Val::Nothing => (lit(Lit::Unit, span), Ty::Unit),
            Val::Local(n) => (name(n, span), self.lookup(n)),
            Val::It => (name("it", span), self.lookup("it")),
            Val::Constant(n) => (
                expr(ExprKind::Constant(ident(n, span)), span),
                self.world.constants.get(n).cloned().unwrap_or(Ty::Unknown),
            ),
            Val::Arguments => (name(&self.names.args, span), Ty::List(Box::new(Ty::Str))),
            Val::Option { kind, option, args } => self.option_value(kind, option, args),
            Val::AsText(inner) => {
                let (v, _) = self.val(inner);
                (call("to_string", vec![arg(v)], span), Ty::Str)
            }
            Val::ItemsIn(inner, written) => self.length(inner, true, *written),
            Val::CharactersIn(inner, written) => self.length(inner, false, *written),
            Val::Op(op, a, b, sides) => self.op(*op, a, b, *sides),
            Val::Negative(inner) => self.negative(inner),
            Val::Field(base, field) => self.field_of(base, field),
            Val::Item(list, position) => self.item_at(list, position, &expected),
            Val::Part(t, a, b) => {
                let args = [t, a, b].into_iter().map(|v| arg(self.val(v).0)).collect();
                (call("substring", args, span), Ty::Str)
            }
            Val::NumberWritten(t) => {
                let (v, _) = self.val(t);
                let parsed = call("parse_int", vec![arg(v)], span);
                (parsed, Ty::Opt(Box::new(Ty::Int)))
            }
            Val::New { kind, fields } => self.new_record(kind, fields),
            Val::Some(inner) => self.some_value(inner, &expected),
            Val::NoValue => (
                expr(ExprKind::None, span),
                Ty::Opt(Box::new(Ty::Unknown)).merge(expected),
            ),
            Val::Success(None) => (
                wrap_ok(lit(Lit::Unit, span), span),
                Ty::Res(Box::new(Ty::Unit), Box::new(Ty::Unknown)),
            ),
            Val::Success(Some(inner)) => self.success_value(inner, &expected),
            Val::Failure(inner) => self.failure_value(inner, &expected),
            Val::Whether(c) => (self.cond(c), Ty::Bool),
            Val::ResultOf(proc, args, written) => self.result_of(proc, args, &expected, *written),
            Val::StoppingResultOf(proc, args) => self.stopping_result_of(proc, args, &expected),
            Val::OutcomeOf(proc, args) => self.call_value(proc, args, &expected),
            Val::SuccessOf(inner) => self.success_of(inner, &expected),
            Val::List(items) => self.list_value(items, &expected),
            Val::EmptyList(Some(kind)) => self.written_empty_list(kind, &expected),
            Val::EmptyList(None) => (
                expr(ExprKind::List(Vec::new()), span),
                Ty::List(Box::new(Ty::Unknown)).merge(expected),
            ),
            Val::NextLine => self.next_line(),
            Val::RestOfInput => self.rest_of_input(),
            Val::Contents(file) => self.contents(file),
            Val::OutcomeOfWriting(value, file) => self.outcome_of_writing(value, file),
            Val::OutcomeOfRenaming(from, to) => (self.renaming(from, to), io_result(Ty::Unit)),
            Val::OutcomeOfSaying {
                value,
                error,
                no_end,
            } => (self.say(value, *error, *no_end), Ty::Unit),
        }
    }

    fn option_value(&mut self, kind: &str, option: &str, args: &[Val]) -> (Expr, Ty) {
        let span = self.span();
        let payload = self.payload(kind, option);
        let args = args
            .iter()
            .enumerate()
            .map(|(i, a)| self.val_expecting(a, payload.get(i)).0)
            .collect();
        let ty = if kind == "IoError" {
            Ty::IoError
        } else {
            Ty::Named(kind.to_string())
        };
        let variant = ExprKind::Variant {
            choice: ident(kind, span),
            option: ident(option, span),
            args,
        };
        (expr(variant, span), ty)
    }

    fn length(&mut self, inner: &Val, items: bool, written: WrittenAt) -> (Expr, Ty) {
        let span = self.span();
        let (v, ty) = self.val(inner);
        let kind = crate::explain::a(&ty.kind_said(&self.world.kind_words));
        let message = match (items, &ty) {
            (_, Ty::Unknown) | (true, Ty::List(_)) | (false, Ty::Str) => None,
            (true, Ty::Str) => Some("a text has characters, not items".to_string()),
            (false, Ty::List(_)) => Some("a list has items, not characters".to_string()),
            (true, _) => Some(format!("only a list has items, and this is {kind}")),
            (false, _) => Some(format!("only a text has characters, and this is {kind}")),
        };
        if let Some(message) = message {
            self.refuse_at(GCode::G0009, &message, written);
        }
        (call("len", vec![arg(v)], span), Ty::Int)
    }

    fn negative(&mut self, inner: &Val) -> (Expr, Ty) {
        let span = self.span();
        let (v, ty) = self.val(inner);
        let negated = ExprKind::Unary {
            op: UnOp::Neg,
            operand: Box::new(v),
        };
        (expr(negated, span), ty)
    }

    fn field_of(&mut self, base: &Val, field: &str) -> (Expr, Ty) {
        let span = self.span();
        let (v, ty) = self.val(base);
        let field_ty = match &ty {
            Ty::Named(record) => self
                .world
                .records
                .get(record)
                .and_then(|fs| fs.iter().find(|(f, _)| f == field))
                .map(|(_, t)| t.clone())
                .unwrap_or(Ty::Unknown),
            _ => Ty::Unknown,
        };
        let taken = ExprKind::Field {
            base: Box::new(v),
            name: ident(field, span),
        };
        (expr(taken, span), field_ty)
    }

    fn item_at(&mut self, list: &Val, position: &Val, expected: &Ty) -> (Expr, Ty) {
        let wanted = Ty::List(Box::new(expected.clone()));
        let (l, ty) = self.val_expecting(list, Some(&wanted));
        let (p, _) = self.val(position);
        let span = self.item_span(&l, position);
        let indexed = ExprKind::Index {
            base: Box::new(l),
            index: Box::new(p),
        };
        (expr(indexed, span), ty.item())
    }

    fn new_record(&mut self, kind: &str, fields: &[(String, Val)]) -> (Expr, Ty) {
        let span = self.span();
        let types = self.world.records.get(kind).cloned().unwrap_or_default();
        let fields = fields
            .iter()
            .map(|(f, v)| {
                let field_ty = types.iter().find(|(g, _)| g == f).map(|(_, t)| t.clone());
                (ident(f, span), self.val_expecting(v, field_ty.as_ref()).0)
            })
            .collect();
        let record = ExprKind::Record {
            name: ident(kind, span),
            fields,
        };
        (expr(record, span), Ty::Named(kind.to_string()))
    }

    fn some_value(&mut self, inner: &Val, expected: &Ty) -> (Expr, Ty) {
        let inner_expected = match expected {
            Ty::Opt(t) => Some((**t).clone()),
            _ => None,
        };
        let (v, ty) = self.val_expecting(inner, inner_expected.as_ref());
        let span = self.holding_span(Holder::Some, v.span.origin);
        (wrapped(Wrapper::Some, v, span), Ty::Opt(Box::new(ty)))
    }

    fn success_value(&mut self, inner: &Val, expected: &Ty) -> (Expr, Ty) {
        let (v, ty) = self.val_expecting(inner, Some(&expected.success()));
        let span = self.holding_span(Holder::Success, v.span.origin);
        (
            wrap_ok(v, span),
            Ty::Res(Box::new(ty), Box::new(Ty::Unknown)),
        )
    }

    fn failure_value(&mut self, inner: &Val, expected: &Ty) -> (Expr, Ty) {
        let err = expected.failure().cloned();
        let (v, ty) = self.val_expecting(inner, err.as_ref());
        let span = self.holding_span(Holder::Failure, v.span.origin);
        (
            wrapped(Wrapper::Err, v, span),
            Ty::Res(Box::new(Ty::Unknown), Box::new(ty)),
        )
    }

    fn result_of(
        &mut self,
        proc: &ProcRef,
        args: &[Val],
        expected: &Ty,
        WrittenAt(written): WrittenAt,
    ) -> (Expr, Ty) {
        let (v, ty) = self.call_value(proc, args, expected);
        if ty.failure().is_some() {
            let candidates = written.map_or_else(Vec::new, |(from, to)| {
                vec![
                    Candidate::of(Edit::Put {
                        after: to,
                        words: STOPPING_NOTE.to_string(),
                    }),
                    Candidate::of(Edit::Swap {
                        from: from + 1,
                        to: from + 2,
                        words: "outcome".to_string(),
                    }),
                ]
            });
            self.refuse_trying(GCode::G0009, UNSAID_FAILURE, candidates);
        }
        (v, ty)
    }

    fn stopping_result_of(&mut self, proc: &ProcRef, args: &[Val], expected: &Ty) -> (Expr, Ty) {
        let span = self.span();
        let failure = self.result.failure().cloned().unwrap_or(Ty::Unknown);
        let wanted = Ty::Res(Box::new(expected.clone()), Box::new(failure));
        let (v, ty) = self.call_value(proc, args, &wanted);
        self.passes_on_failure_of(proc);
        (expr(ExprKind::Try(Box::new(v)), span), ty.success())
    }

    fn success_of(&mut self, inner: &Val, expected: &Ty) -> (Expr, Ty) {
        let failure = self.result.failure().cloned().unwrap_or(Ty::Unknown);
        let wanted = Ty::Res(Box::new(expected.clone()), Box::new(failure));
        let (v, ty) = self.val_expecting(inner, Some(&wanted));
        let span = self.success_span(&v);
        if ty.failure() == Some(&Ty::IoError) {
            self.facts.io_failing = true;
        }
        (expr(ExprKind::Try(Box::new(v)), span), ty.success())
    }

    fn list_value(&mut self, items: &[Val], expected: &Ty) -> (Expr, Ty) {
        let mut item_ty = self.shared_kind(items.iter(), expected.item());
        let only_empty = items
            .iter()
            .all(|item| matches!(item, Val::EmptyList(Some(_))));
        let unkept_items = self.reads_written_kinds && !expected.item().complete();
        let own = (unkept_items && only_empty).then(|| {
            format!(
                "a list of empty lists of {}",
                item_ty.item().plural_said(&self.world.kind_words)
            )
        });
        let mut mapped = Vec::with_capacity(items.len());
        for item in items {
            let (v, t) = self.val_expecting(item, Some(&item_ty));
            item_ty = item_ty.merge(t);
            mapped.push(v);
        }
        let inside: Vec<Option<u32>> = mapped
            .iter()
            .map(|item| Some(item.span.origin).filter(|at| self.unkept_at(*at).is_some()))
            .collect();
        let inherited = inside.iter().flatten().find_map(|at| self.unkept_at(*at));
        let noted = match (own, inherited) {
            (Some(said), _) => Some(self.unkept(&said)),
            (None, Some(message)) => Some(self.unkept_message(message)),
            (None, None) => None,
        };
        if let Some(span) = noted {
            self.hold(span, Shape::List(inside));
        }
        let span = noted.unwrap_or_else(|| self.span());
        (
            expr(ExprKind::List(mapped), span),
            Ty::List(Box::new(item_ty)),
        )
    }

    fn next_line(&mut self) -> (Expr, Ty) {
        let span = self.span();
        self.facts.handles.stdin = true;
        (
            call("read_line", vec![arg(name(&self.names.stdin, span))], span),
            io_result(Ty::Opt(Box::new(Ty::Str))),
        )
    }

    fn rest_of_input(&mut self) -> (Expr, Ty) {
        let span = self.span();
        self.facts.handles.stdin = true;
        (
            call("read_all", vec![arg(name(&self.names.stdin, span))], span),
            io_result(Ty::Str),
        )
    }

    fn contents(&mut self, file: &Val) -> (Expr, Ty) {
        let span = self.span();
        self.facts.handles.fs = true;
        let (f, _) = self.val(file);
        let fs = arg(name(&self.names.fs, span));
        (
            call("read_file", vec![fs, arg(f)], span),
            io_result(Ty::Str),
        )
    }

    fn outcome_of_writing(&mut self, value: &Val, file: &Val) -> (Expr, Ty) {
        let span = self.span();
        self.facts.handles.fs = true;
        let (f, _) = self.val(file);
        let (v, _) = self.val(value);
        let fs = arg(name(&self.names.fs, span));
        (
            call("write_file", vec![fs, arg(f), arg(v)], span),
            io_result(Ty::Unit),
        )
    }

    fn op(&mut self, op: Op, a: &Val, b: &Val, sides: Sides) -> (Expr, Ty) {
        let (left, lt) = self.val(a);
        let (right, rt) = self.val(b);
        let written_empty = |v: &Val| matches!(v, Val::EmptyList(Some(_)));
        let empty_side = written_empty(a) || written_empty(b);
        let division = matches!(op, Op::Divided | Op::DividedDropping);
        let span = if empty_side || division {
            let span = self.noted_span();
            if empty_side {
                self.notes
                    .push((span.origin, Note::Sides(lt.clone(), rt.clone())));
            }
            if division {
                let dropping = op == Op::DividedDropping;
                let after = sides.right.0.map(|(_, to)| to);
                self.notes
                    .push((span.origin, Note::Divided { dropping, after }));
            }
            span
        } else {
            self.span()
        };
        let arith = match op {
            Op::Followed | Op::Plus => Arith::Add,
            Op::Minus => Arith::Sub,
            Op::Times => Arith::Mul,
            Op::Divided | Op::DividedDropping => Arith::Div,
            Op::Remainder => Arith::Rem,
        };
        let ty = match op {
            Op::Followed => {
                let wrong: Vec<&Ty> = [&lt, &rt]
                    .into_iter()
                    .filter(|t| t.known() && **t != Ty::Str)
                    .collect();
                if !wrong.is_empty() {
                    let ends = [(&lt, sides.left), (&rt, sides.right)]
                        .into_iter()
                        .filter(|(t, _)| t.known() && **t != Ty::Str)
                        .map(|(_, WrittenAt(side))| side.map(|(_, to)| as_text_after(to)));
                    let candidates = ends.collect::<Option<Vec<Edit>>>().map(Candidate);
                    self.refuse_trying(
                        GCode::G0009,
                        &followed_by_message(&wrong),
                        candidates.into_iter().collect(),
                    );
                }
                Ty::Str
            }
            Op::Plus if lt == Ty::Str && rt == Ty::Str => {
                self.refuse(
                    GCode::G0009,
                    "plus adds numbers or decimals, and here both sides are texts",
                );
                Ty::Str
            }
            Op::Divided if divides(&lt, &rt, &Ty::Int) => {
                let candidates = remainder_note_after(sides.right.0.map(|(_, to)| to));
                self.refuse_trying(GCode::G0009, UNSAID_REMAINDER, candidates);
                Ty::Int
            }
            Op::DividedDropping if divides(&lt, &rt, &Ty::Float) => {
                self.refuse(GCode::G0003, REMAINDER_OF_DECIMALS);
                Ty::Float
            }
            _ => lt.clone().merge(rt),
        };
        let ty = if matches!(op, Op::Plus) && lt == Ty::Str {
            Ty::Unknown
        } else {
            ty
        };
        (binary(BinOp::Arith(arith), left, right, span), ty)
    }

    fn cond(&mut self, cond: &Cond) -> Expr {
        let span = self.span();
        let joined = |op: BinOp, a: Expr, b: Expr| binary(op, a, b, span);
        match cond {
            Cond::Compare(cmp, a, b, _) => {
                let kind = self.shared_kind([a, b].into_iter(), Ty::Unknown);
                let (left, _) = self.val_expecting(a, Some(&kind));
                let (right, _) = self.val_expecting(b, Some(&kind));
                let op = match cmp {
                    Cmp::Gt => BinOp::Compare(Compare::Gt),
                    Cmp::Lt => BinOp::Compare(Compare::Lt),
                    Cmp::Ge => BinOp::Compare(Compare::Ge),
                    Cmp::Le => BinOp::Compare(Compare::Le),
                    Cmp::Eq => BinOp::Equality(Equality::Eq),
                    Cmp::Ne => BinOp::Equality(Equality::Ne),
                };
                joined(op, left, right)
            }
            Cond::Adjective(adjective, value) => {
                let expected = self.world.adjectives.get(adjective).cloned();
                let (v, _) = self.val_expecting(value, expected.as_ref());
                call(adjective, vec![arg(v)], span)
            }
            Cond::Test(test, values) => {
                let name = match test {
                    Test::Contains => "contains",
                    Test::StartsWith => "starts_with",
                    Test::IsDigit => "is_digit",
                };
                let args = values.iter().map(|v| arg(self.val(v).0)).collect();
                call(name, args, span)
            }
            Cond::Value(v) => self.val(v).0,
            Cond::Not(inner) => {
                let inner = self.cond(inner);
                expr(
                    ExprKind::Unary {
                        op: UnOp::Not,
                        operand: Box::new(inner),
                    },
                    span,
                )
            }
            Cond::Lit(b) => lit(Lit::Bool(*b), span),
            Cond::And(a, b, _) | Cond::Or(a, b, _) => {
                let logic = if matches!(cond, Cond::And(..)) {
                    Logic::And
                } else {
                    Logic::Or
                };
                let a = self.cond(a);
                let b = self.cond(b);
                joined(BinOp::Logic(logic), a, b)
            }
        }
    }
}

fn wrapped(wrapper: Wrapper, value: Expr, span: Span) -> Expr {
    expr(
        ExprKind::Wrapped {
            wrapper,
            value: Box::new(value),
        },
        span,
    )
}

fn wrap_ok(value: Expr, span: Span) -> Expr {
    wrapped(Wrapper::Ok, value, span)
}

fn io_result(ok: Ty) -> Ty {
    Ty::Res(Box::new(ok), Box::new(Ty::IoError))
}

fn builtin_expects(
    builtin: &str,
    params: &[(Mode, BuiltinSlot)],
    index: usize,
    kinds: &[Ty],
    expected: &Ty,
) -> Option<Ty> {
    let from_arguments = params.iter().zip(kinds).find_map(|((_, slot), ty)| {
        let item = match slot {
            BuiltinSlot::ListOfAny => ty.item(),
            BuiltinSlot::ItemOfList => ty.clone(),
            _ => return None,
        };
        (item != Ty::Unknown).then_some(item)
    });
    let from_result = match (pappaya_check::builtin_returns(builtin), expected) {
        (Some(BuiltinReturns::OptionOfItem), Ty::Opt(item)) => Some((**item).clone()),
        _ => None,
    };
    let item = match (from_arguments, from_result) {
        (Some(found), Some(declared)) => Some(declared.merge(found)),
        (found, declared) => found.or(declared),
    };
    match params.get(index)?.1 {
        BuiltinSlot::ListOfStr => Some(Ty::List(Box::new(Ty::Str))),
        BuiltinSlot::ListOfAny => item.map(|item| Ty::List(Box::new(item))),
        BuiltinSlot::ItemOfList => item,
        _ => None,
    }
}

fn builtin_ty(builtin: &str, args: &[Ty]) -> Ty {
    let io = |ok: Ty| Ty::Res(Box::new(ok), Box::new(Ty::IoError));
    match pappaya_check::builtin_returns(builtin) {
        Some(BuiltinReturns::Int) => Ty::Int,
        Some(BuiltinReturns::Str) => Ty::Str,
        Some(BuiltinReturns::Bool) => Ty::Bool,
        Some(BuiltinReturns::ListOfStr) => Ty::List(Box::new(Ty::Str)),
        Some(BuiltinReturns::OptionOfInt) => Ty::Opt(Box::new(Ty::Int)),
        Some(BuiltinReturns::OptionOfItem) => {
            Ty::Opt(Box::new(args.first().map(Ty::item).unwrap_or(Ty::Unknown)))
        }
        Some(BuiltinReturns::LineOrIoError) => io(Ty::Opt(Box::new(Ty::Str))),
        Some(BuiltinReturns::StrOrIoError) => io(Ty::Str),
        Some(BuiltinReturns::UnitOrIoError) => io(Ty::Unit),
        Some(BuiltinReturns::Unit) | None => Ty::Unit,
    }
}

fn always_returns(stmts: &[ast::Stmt]) -> bool {
    stmts.iter().any(|s| match &s.kind {
        ast::StmtKind::Return(_) => true,
        ast::StmtKind::If {
            arms,
            otherwise: Some(otherwise),
        } => arms.iter().all(|(_, b)| always_returns(&b.stmts)) && always_returns(&otherwise.stmts),
        ast::StmtKind::Match { cases, .. } => cases.iter().all(|c| always_returns(&c.body.stmts)),
        _ => false,
    })
}

const STOPPING_NOTE: &str = "(stopping on failure)";
const BACK_BEFORE_A_BRACKETED_FAILURE: &str = "back (failure with";
const REMAINDER_NOTE: &str = "(the remainder is dropped)";

fn as_text_after(to: usize) -> Edit {
    Edit::Put {
        after: to,
        words: "as text".to_string(),
    }
}

pub fn remainder_note_after(after: Option<usize>) -> Vec<Candidate> {
    after
        .map(|after| {
            Candidate::of(Edit::Put {
                after,
                words: REMAINDER_NOTE.to_string(),
            })
        })
        .into_iter()
        .collect()
}

const BRACKETED_FAILURE: &str = "a failure in round brackets after Give back does not say whether the procedure fails or succeeds with a failure inside";
const UNSAID_FAILURE: &str =
    "this procedure can fail, and the result of it does not say what happens when it does";
pub const UNSAID_REMAINDER: &str =
    "dividing whole numbers drops the remainder, and nothing in this sentence says so";
pub const REMAINDER_OF_DECIMALS: &str =
    "the note `(the remainder is dropped)` does not fit here: dividing decimals keeps the fraction";

fn divides(left: &Ty, right: &Ty, kind: &Ty) -> bool {
    let sides = [left, right];
    sides.contains(&kind) && sides.iter().all(|side| !side.known() || *side == kind)
}

fn followed_by_message(wrong: &[&Ty]) -> String {
    let said: Vec<String> = wrong.iter().map(|ty| ty.said()).collect();
    match said.as_slice() {
        [one] => format!("followed by joins two texts, but here one side is {one}"),
        _ => format!(
            "followed by joins two texts, but here the sides are {}",
            said.join(" and ")
        ),
    }
}

fn passes_failure_on(value: &Val) -> bool {
    match value {
        Val::SuccessOf(inner) | Val::Success(Some(inner)) => holds_failure(inner),
        Val::Item(base, _) | Val::Field(base, _) => holds_failure(base),
        _ => false,
    }
}

fn holds_failure(value: &Val) -> bool {
    matches!(value, Val::Failure(_)) || passes_failure_on(value)
}

#[derive(Clone, Copy)]
enum Unchangeable {
    Constant,
    Option,
}

impl Unchangeable {
    fn said(self) -> &'static str {
        match self {
            Unchangeable::Constant => "a constant",
            Unchangeable::Option => "an option",
        }
    }
}

fn unchangeable(place: &Val) -> Option<Unchangeable> {
    match place {
        Val::Constant(_) => Some(Unchangeable::Constant),
        Val::Option { .. } => Some(Unchangeable::Option),
        Val::Field(base, _) | Val::Item(base, _) => unchangeable(base),
        _ => None,
    }
}
