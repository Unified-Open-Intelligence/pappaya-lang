use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use pappaya_english::{
    MOST_OPERATORS, MOST_READING_STEPS, MOST_REFUSALS, Measures, Refusal, SourceFile, TokenAt,
    check_all, measures, read, read_measuring_first, values_mapped,
};
use pappaya_syntax::ast::{Block, Expr, ExprKind, Item, Program, Stmt, StmtKind};
use pappaya_syntax::{MAX_NESTING, parse, render};

const DEPTHS: [usize; 2] = [200, 800];
const MAIN_THREAD_STACK: usize = 8 << 20;
const HANG_BOUND: Duration = Duration::from_secs(60);
const CAPPED_HANG_BOUND: Duration = Duration::from_secs(600);
const COPIES: usize = 60;
const CLASHING_STEPS: usize = 3;

const CONDITION: &str = "the x is 1";
const LEVEL_PLUSES: usize = 97;
const SAID_PLUSES: usize = 95;
const PAST_THE_LEVELS: usize = 300;
const GROWTH: [(usize, usize); 4] = [(32, 502), (64, 982), (128, 1942), (256, 3862)];
const MOST_GROWTH_PER_DOUBLING: f64 = 2.5;
const FLAT_ACCEPTED: [(usize, usize); 2] = [(32, 1426), (64, 4882)];
const FLAT_REFUSED: [usize; 2] = [128, 256];
const FLAT_LEVEL_JOINS: usize = 96;
const REFUSED_JOINS: usize = 800;
const REPEATS: usize = 10;
const WITNESS_ITEMS: usize = 633;
const TWIN_STEPS: usize = 997_627;
const EXACT_BRACKETED: usize = 395;
const EXACT_LAST: &str = "the negative of the negative of the negative of 1";
const CASE_ITEMS: usize = 460;
const READINGS_LISTED_ITEMS: usize = 100;
const READINGS_UNLISTED_ITEMS: usize = 500;
const READINGS_UNLISTED_STEPS: usize = 627_263;
const READINGS_LISTED_REPLAYED: usize = 50_534;
const SHIFTED_JOINS: usize = 130;
const SHIFTED_OPERATORS: usize = 132;
const SHIFTED_REPLAYED: usize = 3_988;
const BENCH_INPUTS: [(&str, usize); 2] = [
    ("bench/programs/balanced-joins-800.pap", REFUSED_JOINS),
    ("bench/programs/balanced-joins-256.pap", 256),
];

const BRACKETS_OVER: &str = "this sentence has more than 100 round brackets open at once: its 101st \"(\" is the 101st open";
const LATER_BRACKET_OVER: &str = "this sentence has more than 100 round brackets open at once: its 102nd \"(\" is the 101st open";
const PLUS_LEVELS_OVER: &str =
    "this nests more than 100 levels deep: its 98th \"plus\" takes it to level 101";
const SAID_LEVELS_OVER: &str =
    "this nests more than 100 levels deep: its 96th \"plus\" takes it to level 101";
const LEVELS_OVER: &str = "this nests more than 100 levels deep";
const AND_LEVELS_OVER: &str =
    "this nests more than 100 levels deep: its 97th \"and\" takes it to level 101";
const PLUS_OVER: &str =
    "this value has more than 256 operators: reading stopped at its 257th, \"plus\"";
const AND_OVER: &str =
    "this value has more than 256 operators: reading stopped at its 257th, \"and\"";
const STEPS_OVER: &str = "reading this sentence takes more than 1,000,000 steps";
const ITEMS_OF_A_NUMBER: &str = "only a list has items, and this is a number";

fn main_file(text: String) -> Vec<SourceFile> {
    vec![SourceFile {
        name: "main.pap".to_string(),
        text,
    }]
}

fn refusal_code(files: &[SourceFile]) -> Option<&'static str> {
    read(files).err().map(|refusal| refusal.kind.id())
}

fn refused(files: &[SourceFile]) -> Box<Refusal> {
    let start: String = files[0].text.chars().take(80).collect();
    read(files)
        .err()
        .unwrap_or_else(|| panic!("accepted: {start}"))
}

fn said(refusal: &Refusal) -> (&'static str, String, String) {
    (
        refusal.kind.id(),
        refusal.at.to_string(),
        refusal.message.clone(),
    )
}

fn refusal_said(
    code: &'static str,
    sentence: u32,
    message: &str,
) -> (&'static str, String, String) {
    (
        code,
        format!("main.pap, sentence {sentence} (main.pap:{sentence}:1)"),
        message.to_string(),
    )
}

fn token_at(files: &[SourceFile], line: usize, needle: &str, nth: usize) -> Option<TokenAt> {
    let written = files[0].text.lines().nth(line - 1).expect("the line");
    let skip = usize::from(needle.starts_with(' '));
    let (at, _) = written
        .match_indices(needle)
        .nth(nth - 1)
        .unwrap_or_else(|| panic!("no {nth} {needle:?} on line {line}"));
    Some(TokenAt {
        file: "main.pap".to_string(),
        line: u32::try_from(line).expect("a short file"),
        col: u32::try_from(at + skip + 1).expect("a short line"),
    })
}

fn measured(files: &[SourceFile], sentence: usize) -> Measures {
    measures(files)[sentence]
}

fn within_the_hang_bound<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    within(HANG_BOUND, work)
}

fn within<T: Send + 'static>(bound: Duration, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (finished, outcome) = mpsc::channel();
    thread::Builder::new()
        .stack_size(MAIN_THREAD_STACK)
        .spawn(move || finished.send(work()))
        .expect("a thread with the stack the CLI's main thread has");
    match outcome.recv_timeout(bound) {
        Ok(value) => value,
        Err(RecvTimeoutError::Timeout) => {
            panic!("the reading did not finish within {bound:?}")
        }
        Err(RecvTimeoutError::Disconnected) => panic!("the reading panicked"),
    }
}

fn block_level(block: &Block, level: usize) -> usize {
    block
        .stmts
        .iter()
        .map(|stmt| stmt_level(stmt, level + 1))
        .fold(level, usize::max)
}

fn stmt_level(stmt: &Stmt, level: usize) -> usize {
    let value = |expr: &Expr| expr_level(expr, level + 1);
    let body = |block: &Block| block_level(block, level + 1);
    match &stmt.kind {
        StmtKind::Let { value: v, .. } | StmtKind::Expr(v) | StmtKind::Return(Some(v)) => value(v),
        StmtKind::Return(None) => level,
        StmtKind::Assign { target, value: v } => value(target).max(value(v)),
        StmtKind::If { arms, otherwise } => arms
            .iter()
            .map(|(condition, block)| value(condition).max(body(block)))
            .chain(otherwise.iter().map(body))
            .fold(level, usize::max),
        StmtKind::While { cond, body: block } => value(cond).max(body(block)),
        StmtKind::For {
            iter, body: block, ..
        } => value(iter).max(body(block)),
        StmtKind::Match { scrutinee, cases } => cases
            .iter()
            .map(|case| body(&case.body))
            .fold(value(scrutinee), usize::max),
    }
}

fn expr_level(expr: &Expr, level: usize) -> usize {
    let children: Vec<&Expr> = match &expr.kind {
        ExprKind::Lit(_) | ExprKind::Name(_) | ExprKind::Constant(_) | ExprKind::None => Vec::new(),
        ExprKind::Unary { operand: inner, .. }
        | ExprKind::Field { base: inner, .. }
        | ExprKind::Try(inner)
        | ExprKind::Wrapped { value: inner, .. } => vec![inner],
        ExprKind::Binary { left, right, .. } => vec![left, right],
        ExprKind::Index { base, index } => vec![base, index],
        ExprKind::Call { args, .. } => args.iter().map(|arg| &arg.value).collect(),
        ExprKind::Record { fields, .. } => fields.iter().map(|(_, value)| value).collect(),
        ExprKind::Variant { args, .. } | ExprKind::List(args) => args.iter().collect(),
    };
    children
        .into_iter()
        .map(|child| expr_level(child, level + 1))
        .fold(level, usize::max)
}

fn main_body(program: &Program) -> &Block {
    program
        .items
        .iter()
        .find_map(|item| match item {
            Item::Function(def) if def.name.text == "main" => Some(&def.body),
            _ => None,
        })
        .expect("a main function")
}

fn deepest(program: &Program) -> usize {
    block_level(main_body(program), 1)
}

fn deepened(program: &Program) -> Program {
    let mut grown = program.clone();
    let body = grown
        .items
        .iter_mut()
        .find_map(|item| match item {
            Item::Function(def) if def.name.text == "main" => Some(&mut def.body),
            _ => None,
        })
        .expect("a main function");
    let StmtKind::Let { value, .. } = &mut body.stmts[0].kind else {
        panic!("the first statement is the Let of the chain")
    };
    let ExprKind::Binary { op, right, .. } = &value.kind else {
        panic!("the Let holds the chain")
    };
    *value = Expr {
        kind: ExprKind::Binary {
            op: *op,
            left: Box::new(value.clone()),
            right: right.clone(),
        },
        span: value.span,
    };
    grown
}

fn strict_code(text: &str) -> Option<&'static str> {
    parse(text).err().map(|diagnostic| diagnostic.code.id())
}

fn balanced(leaves: usize, leaf: &str, joint: &str) -> String {
    if leaves == 1 {
        return leaf.to_string();
    }
    let part = |count: usize| {
        let inner = balanced(count, leaf, joint);
        if count == 1 {
            inner
        } else {
            format!("({inner})")
        }
    };
    let left = leaves / 2;
    format!("{}{joint}{}", part(left), part(leaves - left))
}

fn joined_if(condition: &str) -> Vec<SourceFile> {
    main_file(format!("Let the x be 1.\nIf {condition}, say \"y\".\n"))
}

fn balanced_joins(joins: usize) -> Vec<SourceFile> {
    joined_if(&balanced(joins + 1, CONDITION, " and "))
}

fn flat_joins(joins: usize) -> Vec<SourceFile> {
    joined_if(&vec![CONDITION; joins + 1].join(" and "))
}

fn bracketed(depth: usize) -> Vec<SourceFile> {
    main_file(format!(
        "Say {}1{}.\n",
        "(".repeat(depth),
        ")".repeat(depth)
    ))
}

fn strict_bracketed(open: usize) -> String {
    let parentheses = open - 1;
    format!(
        "function main() {{ let x = {}1{}; }}",
        "(".repeat(parentheses),
        ")".repeat(parentheses)
    )
}

fn summed(pluses: usize) -> Vec<SourceFile> {
    main_file(format!(
        "Let the y be {}.\nSay the y.\n",
        vec!["1"; pluses + 1].join(" plus ")
    ))
}

fn said_sum(pluses: usize) -> Vec<SourceFile> {
    main_file(format!("Say {}.\n", vec!["1"; pluses + 1].join(" plus ")))
}

fn balanced_sum(operators: usize) -> Vec<SourceFile> {
    main_file(format!("Say {}.\n", balanced(operators + 1, "1", " plus ")))
}

fn listed_sums(first: usize, second: usize) -> Vec<SourceFile> {
    main_file(format!(
        "Let the xs be a list of {}, {} and 1.\nSay the number of items in the xs.\n",
        balanced(first + 1, "1", " plus "),
        balanced(second + 1, "1", " plus ")
    ))
}

fn items(count: usize) -> String {
    format!("a list of {} and 1", vec!["1"; count - 1].join(", "))
}

fn listed(count: usize) -> Vec<SourceFile> {
    main_file(format!(
        "Let the xs be {}.\nSay the number of items in the xs.\n",
        items(count)
    ))
}

fn two_readings_holding(count: usize) -> Vec<SourceFile> {
    main_file(format!(
        "If true and true or false, let the xs be {}.\n",
        items(count)
    ))
}

fn listed_exactly() -> Vec<SourceFile> {
    let mut written = vec!["1"; WITNESS_ITEMS - 2];
    for item in written.iter_mut().take(EXACT_BRACKETED) {
        *item = "(1)";
    }
    main_file(format!(
        "Let the xs be a list of {} and {EXACT_LAST}.\nSay the number of items in the xs.\n",
        written.join(", ")
    ))
}

fn cases(said: &[String]) -> Vec<SourceFile> {
    main_file(format!(
        "Let the x be 1.\nDepending on the x: {}.\n",
        said.iter()
            .enumerate()
            .map(|(index, value)| format!("if it is {}, let the ys be {value}", index + 1))
            .collect::<Vec<_>>()
            .join("; ")
    ))
}

fn precedence(value: &str) -> Vec<SourceFile> {
    main_file(format!(
        "Let the x be 1.\nLet the y be 2.\nLet the z be 3.\nLet the w be {value}.\nSay the w.\n"
    ))
}

#[test]
fn round_brackets_stop_at_the_nesting_limit_in_english_and_in_strict_code() {
    let accepted = bracketed(MAX_NESTING);
    assert!(read(&accepted).is_ok());
    assert_eq!(measured(&accepted, 0).brackets, MAX_NESTING);
    let over = bracketed(MAX_NESTING + 1);
    let refusal = refused(&over);
    assert_eq!(said(&refusal), refusal_said("P0008", 1, BRACKETS_OVER));
    assert_eq!(refusal.token, token_at(&over, 1, "(", MAX_NESTING + 1));
    let later = main_file(format!(
        "Say (1) plus {}1{}.\n",
        "(".repeat(MAX_NESTING + 1),
        ")".repeat(MAX_NESTING + 1)
    ));
    let refusal = refused(&later);
    assert_eq!(said(&refusal), refusal_said("P0008", 1, LATER_BRACKET_OVER));
    assert_eq!(refusal.token, token_at(&later, 1, "(", MAX_NESTING + 2));
    assert_eq!(strict_code(&strict_bracketed(MAX_NESTING)), None);
    assert_eq!(
        strict_code(&strict_bracketed(MAX_NESTING + 1)),
        Some("P0008")
    );
}

#[test]
fn a_bracket_past_the_operator_cutoff_is_never_read() {
    let files = main_file(format!(
        "Say {} plus {}1{}.\n",
        balanced(MOST_OPERATORS + 2, "1", " plus "),
        "(".repeat(MAX_NESTING + 1),
        ")".repeat(MAX_NESTING + 1)
    ));
    let refusal = refused(&files);
    assert_eq!(said(&refusal), refusal_said("G0010", 1, PLUS_OVER));
    assert_eq!(
        refusal.token,
        token_at(&files, 1, " plus ", MOST_OPERATORS + 1)
    );
}

#[test]
fn a_generated_wrapper_moves_the_depth_boundary() {
    let accepted = said_sum(SAID_PLUSES);
    let program = read(&accepted).expect("95 said pluses read");
    assert_eq!(deepest(&program), MAX_NESTING);
    let over = said_sum(SAID_PLUSES + 1);
    let refusal = refused(&over);
    assert_eq!(said(&refusal), refusal_said("P0008", 1, SAID_LEVELS_OVER));
    assert_eq!(refusal.token, token_at(&over, 1, " plus ", SAID_PLUSES + 1));
}

#[test]
fn the_generated_level_stops_at_the_nesting_limit_in_english_and_in_strict_code() {
    let accepted = summed(LEVEL_PLUSES);
    let program = read(&accepted).expect("97 pluses read");
    let level = deepest(&program);
    println!("{LEVEL_PLUSES} pluses: the deepest node of the strict code is at level {level}");
    assert_eq!(level, MAX_NESTING);
    let strict = parse(&render(&program)).expect("the strict twin parses");
    assert_eq!(deepest(&strict), MAX_NESTING);
    let grown = deepened(&strict);
    let grown_level = deepest(&grown);
    println!(
        "{} pluses: the deepest node of the strict code is at level {grown_level}",
        LEVEL_PLUSES + 1
    );
    assert_eq!(grown_level, MAX_NESTING + 1);
    assert_eq!(strict_code(&render(&grown)), Some("P0008"));
    let over = summed(LEVEL_PLUSES + 1);
    assert_eq!(
        said(&refused(&over)),
        refusal_said("P0008", 1, PLUS_LEVELS_OVER)
    );
    let operators = measured(&over, 0).operators;
    assert_eq!(operators, LEVEL_PLUSES + 1);
    assert!(operators < MOST_OPERATORS);
}

#[test]
fn a_value_holds_at_most_256_operators_whatever_its_grouping() {
    let accepted = balanced_sum(MOST_OPERATORS);
    assert!(read(&accepted).is_ok());
    assert_eq!(measured(&accepted, 0).operators, MOST_OPERATORS);
    let over = balanced_sum(MOST_OPERATORS + 1);
    let shown = measured(&over, 0);
    println!("{} operators: {shown:?}", MOST_OPERATORS + 1);
    assert!(shown.brackets < 10);
    assert_eq!(shown.operators, MOST_OPERATORS + 1);
    let refusal = refused(&over);
    assert_eq!(said(&refusal), refusal_said("G0010", 1, PLUS_OVER));
    assert_eq!(
        refusal.token,
        token_at(&over, 1, " plus ", MOST_OPERATORS + 1)
    );
}

#[test]
fn operators_are_totalled_across_the_items_of_one_list() {
    let half = MOST_OPERATORS / 2;
    assert!(read(&listed_sums(half, half)).is_ok());
    let over = listed_sums(half, half + 1);
    assert_eq!(measured(&over, 0).operators, MOST_OPERATORS + 1);
    let refusal = refused(&over);
    assert_eq!(said(&refusal), refusal_said("G0010", 1, PLUS_OVER));
    assert_eq!(
        refusal.token,
        token_at(&over, 1, " plus ", MOST_OPERATORS + 1)
    );
}

#[test]
fn each_value_of_one_sentence_holds_its_own_256_operators() {
    let each = MOST_OPERATORS - 56;
    let files = main_file(format!(
        "Let the x be 1.\nIf {}, let the y be {}.\n",
        balanced(each + 1, CONDITION, " and "),
        balanced(each + 1, "1", " plus ")
    ));
    assert!(read(&files).is_ok(), "two values of 200 operators each");
    assert_eq!(measured(&files, 1).operators, 2 * each);
}

#[test]
fn the_budget_and_the_reading_come_from_the_same_sentence() {
    for source in [
        "",
        "Say 1.\nSay 2.\n",
        "Say the sum of.\n",
        "Say (1 plus 2).\n",
    ] {
        let files = main_file(source.to_owned());
        let (first, result) = read_measuring_first(&files);
        assert_eq!(first, measures(&files).first().copied());
        let describe = |reading: Result<Program, Box<Refusal>>| {
            reading
                .map(|program| render(&program))
                .map_err(|error| said(&error))
        };
        assert_eq!(describe(result), describe(read(&files)));
    }
}

#[test]
fn reading_work_stops_after_a_million_steps() {
    let (witness, twin, exact) = within_the_hang_bound(|| {
        let (over, witness) = read_measuring_first(&listed(WITNESS_ITEMS));
        let (under, twin) = read_measuring_first(&listed(WITNESS_ITEMS - 1));
        let (limit, exact) = read_measuring_first(&listed_exactly());
        (
            (over.expect("the witness sentence"), witness.err()),
            (under.expect("the shorter sentence"), twin.is_ok()),
            (limit.expect("the exact-limit sentence"), exact.is_ok()),
        )
    });
    println!("exactly: {:?}", exact.0);
    assert_eq!(exact.0.steps, MOST_READING_STEPS);
    assert!(
        exact.1,
        "a sentence read in exactly 1,000,000 steps is accepted"
    );
    println!("{WITNESS_ITEMS} items: {:?}", witness.0);
    println!("{} items: {:?}", WITNESS_ITEMS - 1, twin.0);
    assert_eq!(witness.0.steps, MOST_READING_STEPS + 1);
    assert_eq!((witness.0.brackets, witness.0.operators), (0, 0));
    let refusal = witness.1.expect("the witness is refused");
    assert_eq!(said(&refusal), refusal_said("G0011", 1, STEPS_OVER));
    assert_eq!(twin.0.steps, TWIN_STEPS);
    assert!(twin.0.steps <= MOST_READING_STEPS);
    assert!(twin.1, "one item fewer is accepted");
}

fn copied(sentence: String) -> Vec<SourceFile> {
    main_file(format!("{sentence}\n").repeat(COPIES))
}

fn capped(files: &[SourceFile]) -> Vec<(&'static str, String, String)> {
    let refused = check_all(files).err().expect("the copies are refused");
    assert!(refused.stopped, "the cap stops the reading");
    refused.refusals.iter().map(said).collect()
}

fn each_sentence(code: &'static str, message: &str) -> Vec<(&'static str, String, String)> {
    (1..=MOST_REFUSALS)
        .map(|sentence| refusal_said(code, u32::try_from(sentence).expect("a sentence"), message))
        .collect()
}

#[test]
fn reading_stops_at_the_50th_operator_cap_refusal_within_50_sentences_of_work() {
    let over = format!("Say {}.", balanced(MOST_OPERATORS + 2, "1", " plus "));
    let one = measured(&main_file(format!("{over}\n")), 0).steps;
    let files = copied(over);
    let measured = measures(&files);
    let read: Vec<usize> = measured.iter().map(|measures| measures.steps).collect();
    println!("one: {one} steps; the copies: {read:?}");
    assert_eq!(read.len(), COPIES);
    assert!(read[..MOST_REFUSALS].iter().all(|&steps| steps == one));
    assert!(read[MOST_REFUSALS..].iter().all(|&steps| steps == 0));
    assert!(read.iter().sum::<usize>() <= MOST_REFUSALS * one);
    assert_eq!(capped(&files), each_sentence("G0010", PLUS_OVER));
}

#[test]
fn the_steps_of_a_head_refused_in_their_own_stage_are_never_read() {
    let over = format!("Say {}.", balanced(MOST_OPERATORS + 2, "1", " plus "));
    let steps: String = (1..=CLASHING_STEPS)
        .map(|number| format!("{number}. {over}\n"))
        .collect();
    let files = main_file(format!(
        "The limit is 5.\nTo show using limit (number):\n{steps}Show using 1.\n"
    ));
    let read: Vec<usize> = measures(&files).iter().map(|m| m.steps).collect();
    assert_eq!(read.len(), CLASHING_STEPS + 3);
    assert!(
        read[2..2 + CLASHING_STEPS].iter().all(|&steps| steps == 0),
        "{read:?}"
    );
    let refused = check_all(&files).err().expect("the head is refused");
    let codes: Vec<(&str, String)> = refused
        .refusals
        .iter()
        .map(|refusal| (refusal.code(), refusal.at.to_string()))
        .collect();
    assert_eq!(
        codes,
        [("G0006", "main.pap, sentence 2 (main.pap:2:1)".to_string())]
    );
}

#[test]
fn the_kinds_stage_stops_at_the_50th_refusal_and_maps_no_sentence_after_it() {
    let files = copied("Say the number of items in 1.".to_string());
    assert_eq!(capped(&files), each_sentence("G0009", ITEMS_OF_A_NUMBER));
    assert_eq!(values_mapped(&files), MOST_REFUSALS);
}

#[test]
fn reading_stops_at_the_50th_work_ceiling_refusal() {
    let said = within(CAPPED_HANG_BOUND, || {
        capped(&copied(format!("Let the xs be {}.", items(WITNESS_ITEMS))))
    });
    assert_eq!(said, each_sentence("G0011", STEPS_OVER));
}

#[test]
fn the_readings_of_a_refusal_are_read_again_within_the_steps_of_one_sentence() {
    let (listed, unlisted) = within_the_hang_bound(|| {
        let listed = two_readings_holding(READINGS_LISTED_ITEMS);
        let unlisted = two_readings_holding(READINGS_UNLISTED_ITEMS);
        (
            (measured(&listed, 0), refused(&listed)),
            (measured(&unlisted, 0), refused(&unlisted)),
        )
    });
    let list = items(READINGS_LISTED_ITEMS);
    println!("{READINGS_LISTED_ITEMS} items: {:?}", listed.0);
    assert_eq!(listed.0.replayed, READINGS_LISTED_REPLAYED);
    let listed = listed.1;
    assert_eq!(
        listed.readings,
        [
            format!("If (true and true) or false, let the xs be {list}."),
            format!("If true and (true or false), let the xs be {list}."),
        ]
    );
    println!("{READINGS_UNLISTED_ITEMS} items: {:?}", unlisted.0);
    assert_eq!(unlisted.0.steps, READINGS_UNLISTED_STEPS);
    assert!(unlisted.0.steps <= MOST_READING_STEPS);
    assert_eq!(unlisted.0.replayed, MOST_READING_STEPS + 1);
    assert_eq!(
        said(&unlisted.1),
        refusal_said("G0002", 1, "this sentence has more than one meaning")
    );
    assert!(unlisted.1.readings.is_empty());
}

#[test]
fn each_reading_read_again_keeps_the_operator_limit_alone() {
    let joined = balanced(SHIFTED_JOINS + 1, CONDITION, " and ");
    let files = joined_if(&format!("({joined}) and true or false"));
    let (measures, refusal) = within_the_hang_bound(move || (measured(&files, 1), refused(&files)));
    println!("shifted: {measures:?}");
    assert_eq!(measures.operators, SHIFTED_OPERATORS);
    assert!(2 * measures.operators > MOST_OPERATORS);
    assert_eq!(measures.replayed, SHIFTED_REPLAYED);
    assert_eq!(
        refusal.readings,
        [
            format!("If (({joined}) and true) or false, say \"y\"."),
            format!("If ({joined}) and (true or false), say \"y\"."),
        ]
    );
}

#[test]
fn the_cases_of_one_sentence_share_its_reading_work() {
    let list = items(CASE_ITEMS);
    let (one, two) = within_the_hang_bound(move || {
        let one = cases(&[list.clone(), "2".to_string()]);
        let two = cases(&[list.clone(), list]);
        (
            (measured(&one, 1), read(&one).is_ok()),
            (measured(&two, 1), read(&two).err()),
        )
    });
    println!("one case of {CASE_ITEMS} items: {:?}", one.0);
    assert!(one.0.steps <= MOST_READING_STEPS);
    assert!(one.1, "one heavy case is accepted");
    assert_eq!(two.0.steps, MOST_READING_STEPS + 1);
    let refusal = two.1.expect("two heavy cases are refused");
    assert_eq!(said(&refusal), refusal_said("G0011", 2, STEPS_OVER));
}

#[test]
fn each_measure_is_counted_apart_from_the_others() {
    for (value, brackets, level) in [
        ("the x plus the y times the z", 0, 5),
        ("(the x plus the y) times the z", 1, 5),
    ] {
        let files = precedence(value);
        let program = read(&files).unwrap_or_else(|refusal| panic!("{value}: {refusal}"));
        let shown = measured(&files, 3);
        assert_eq!((shown.operators, shown.brackets), (2, brackets), "{value}");
        assert_eq!(
            stmt_level(&main_body(&program).stmts[3], 2),
            level,
            "{value}"
        );
    }
}

#[test]
fn nesting_read_before_the_257th_operator_is_reported_before_the_operator_count() {
    let files = summed(PAST_THE_LEVELS);
    let refusal = refused(&files);
    assert_eq!(said(&refusal), refusal_said("P0008", 1, LEVELS_OVER));
    assert_eq!(refusal.token, None);
    assert_eq!(measured(&files, 0).operators, MOST_OPERATORS + 1);
}

#[test]
fn balanced_joins_grow_at_most_two_and_a_half_times_per_doubling() {
    let counted = within_the_hang_bound(|| {
        GROWTH.map(|(joins, _)| {
            let files = balanced_joins(joins);
            let program = read(&files).ok().map(|program| deepest(&program));
            (joins, measured(&files, 1), program)
        })
    });
    for ((joins, shown, level), (_, steps)) in counted.iter().zip(GROWTH) {
        println!("{joins} balanced joins: {shown:?}, deepest level {level:?}");
        assert_eq!(shown.steps, steps, "{joins} joins");
        assert!(level.is_some_and(|level| level < 20), "{joins} joins");
    }
    for pair in GROWTH.windows(2) {
        let grown = pair[1].1 as f64 / pair[0].1 as f64;
        assert!(grown <= MOST_GROWTH_PER_DOUBLING, "{pair:?}: {grown}");
    }
}

#[test]
fn a_flat_chain_of_joins_is_refused_once_it_nests_past_the_limit() {
    let (accepted, refusals) = within_the_hang_bound(|| {
        let accepted = FLAT_ACCEPTED.map(|(joins, _)| {
            let files = flat_joins(joins);
            (measured(&files, 1), read(&files).is_ok())
        });
        let refusals = FLAT_REFUSED.map(|joins| {
            let files = flat_joins(joins);
            let refusal = refused(&files);
            let wanted = token_at(&files, 2, " and ", FLAT_LEVEL_JOINS + 1);
            (said(&refusal), refusal.token == wanted)
        });
        (accepted, refusals)
    });
    for ((shown, read), (joins, steps)) in accepted.iter().zip(FLAT_ACCEPTED) {
        println!("{joins} flat joins: {shown:?}");
        assert!(read, "{joins} joins");
        assert_eq!(shown.steps, steps, "{joins} joins");
    }
    for (refusal, placed) in refusals {
        assert_eq!(refusal, refusal_said("P0008", 2, AND_LEVELS_OVER));
        assert!(placed, "the refusal names the 97th \"and\"");
    }
    let program = read(&flat_joins(FLAT_LEVEL_JOINS)).expect("96 flat joins read");
    let level = deepest(&program);
    println!(
        "{FLAT_LEVEL_JOINS} flat joins: the deepest node of the strict code is at level {level}"
    );
    assert_eq!(level, MAX_NESTING);
    assert_eq!(
        said(&refused(&flat_joins(FLAT_LEVEL_JOINS + 1))),
        refusal_said("P0008", 2, AND_LEVELS_OVER)
    );
}

#[test]
fn eight_hundred_balanced_joins_are_refused_at_their_257th_operator_every_time() {
    let files = balanced_joins(REFUSED_JOINS);
    let wanted = token_at(&files, 2, " and ", MOST_OPERATORS + 1);
    let runs = within_the_hang_bound(move || {
        (0..REPEATS)
            .map(|_| {
                let refusal = refused(&files);
                (said(&refusal), refusal.token, measured(&files, 1).operators)
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(runs.len(), REPEATS);
    for (refusal, token, operators) in runs {
        assert_eq!(refusal, refusal_said("G0010", 2, AND_OVER));
        assert_eq!(token, wanted);
        assert_eq!(operators, MOST_OPERATORS + 1);
    }
}

#[test]
fn the_bench_inputs_are_the_generated_balanced_conditions() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (path, joins) in BENCH_INPUTS {
        let written = fs::read_to_string(root.join(path))
            .unwrap_or_else(|error| panic!("cannot read {path}: {error}"));
        assert_eq!(written, balanced_joins(joins)[0].text, "{path}");
    }
}

fn nested_negatives(depth: usize) -> Vec<SourceFile> {
    main_file(format!("Say {}5.", "the negative of ".repeat(depth)))
}

#[test]
fn deeply_nested_phrases_are_refused_within_the_hang_bound() {
    let codes = within_the_hang_bound(|| {
        DEPTHS.map(|depth| (depth, refusal_code(&nested_negatives(depth))))
    });
    for (depth, code) in codes {
        assert_eq!(code, Some("P0008"), "{depth} nested phrases");
    }
}

const JOINED_CONDITIONS: usize = 1000;

fn joined_conditions(condition: &str, joint: &str) -> Vec<SourceFile> {
    joined_if(&vec![condition; JOINED_CONDITIONS].join(joint))
}

#[test]
fn a_thousand_joined_conditions_are_refused_within_the_hang_bound() {
    let shapes = [
        ("the x is 1", " and ", "P0008"),
        ("the x is 1", " or ", "P0008"),
        ("the x is 1 or the x is 2", " and ", "P0008"),
        ("the x is more than 1 plus 1 times 2", " and ", "G0010"),
        ("(the x is 1 or the x is 2) is false", " and ", "P0008"),
        ("the x is not 2", " or ", "P0008"),
    ];
    let failures = within_the_hang_bound(move || {
        let mut failures = Vec::new();
        for (condition, joint, wanted) in shapes {
            let code = refusal_code(&joined_conditions(condition, joint));
            if code != Some(wanted) {
                failures.push(format!(
                    "{JOINED_CONDITIONS} of `{condition}` joined by `{}`: {code:?}, not {wanted}",
                    joint.trim()
                ));
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
