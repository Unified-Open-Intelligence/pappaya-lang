use pappaya_diag::{Diagnostic, Span};
use pappaya_syntax::ast::{Block, FnDef, Item, Program, Stmt, StmtKind};

pub fn written_brackets(item: &Item) -> Result<(), Diagnostic> {
    let Err(written) = reparsed(item) else {
        return Ok(());
    };
    let span = match item {
        Item::Function(def) => first_unwritten(def)
            .unwrap_or_else(|| def.ret.as_ref().map_or(def.span, |ret| ret.span)),
        Item::Struct(def) => def.span,
        Item::Enum(def) => def.span,
        Item::Const(def) => def.span,
    };
    Err(Diagnostic { span, ..written })
}

fn reparsed(item: &Item) -> Result<(), Diagnostic> {
    let alone = Program {
        items: vec![item.clone()],
    };
    pappaya_syntax::parse(&pappaya_syntax::render(&alone)).map(|_| ())
}

fn first_unwritten(def: &FnDef) -> Option<Span> {
    let head = |body: Block| {
        Item::Function(FnDef {
            body,
            ..def.clone()
        })
    };
    let empty = Block {
        stmts: Vec::new(),
        span: def.body.span,
    };
    if reparsed(&head(empty)).is_err() {
        return None;
    }
    first_in(&def.body, &head)
}

fn first_in(block: &Block, wrap: &dyn Fn(Block) -> Item) -> Option<Span> {
    let within = |stmt: Stmt| Block {
        stmts: vec![stmt],
        span: block.span,
    };
    for stmt in &block.stmts {
        if reparsed(&wrap(within(emptied(stmt)))).is_err() {
            return Some(stmt.span);
        }
        for (index, child) in child_blocks(stmt).into_iter().enumerate() {
            let rewrap = |inner: Block| wrap(within(holding(stmt, index, inner)));
            if let Some(span) = first_in(child, &rewrap) {
                return Some(span);
            }
        }
    }
    None
}

fn child_blocks(stmt: &Stmt) -> Vec<&Block> {
    match &stmt.kind {
        StmtKind::If { arms, otherwise } => arms
            .iter()
            .map(|(_, body)| body)
            .chain(otherwise.iter())
            .collect(),
        StmtKind::While { body, .. } | StmtKind::For { body, .. } => vec![body],
        StmtKind::Match { cases, .. } => cases.iter().map(|case| &case.body).collect(),
        _ => Vec::new(),
    }
}

fn child_blocks_mut(stmt: &mut Stmt) -> Vec<&mut Block> {
    match &mut stmt.kind {
        StmtKind::If { arms, otherwise } => arms
            .iter_mut()
            .map(|(_, body)| body)
            .chain(otherwise.iter_mut())
            .collect(),
        StmtKind::While { body, .. } | StmtKind::For { body, .. } => vec![body],
        StmtKind::Match { cases, .. } => cases.iter_mut().map(|case| &mut case.body).collect(),
        _ => Vec::new(),
    }
}

fn emptied(stmt: &Stmt) -> Stmt {
    let mut out = stmt.clone();
    for block in child_blocks_mut(&mut out) {
        block.stmts.clear();
    }
    out
}

fn holding(stmt: &Stmt, index: usize, inner: Block) -> Stmt {
    let mut out = emptied(stmt);
    if let Some(block) = child_blocks_mut(&mut out).into_iter().nth(index) {
        *block = inner;
    }
    out
}
