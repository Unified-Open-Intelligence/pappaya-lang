use pappaya_diag::{Diagnostic, Span};

use crate::ast::*;
use crate::layout::{Doc, concat, group, nest, print, text};
use crate::nesting::deep;
use crate::parser::{mode_prefix, parse, render_lit, render_pattern, render_type};
use crate::shape::shape;

#[derive(Debug)]
pub enum FormatError {
    Syntax(Diagnostic),
    Changed,
}

pub fn format(source: &str) -> Result<String, FormatError> {
    let program = parse(source).map_err(FormatError::Syntax)?;
    let formatted = layout(&program);
    same_program(&program, &formatted)?;
    Ok(formatted)
}

pub fn same_program(original: &Program, formatted: &str) -> Result<(), FormatError> {
    match parse(formatted) {
        Ok(again) if shape(&again) == shape(original) => Ok(()),
        _ => Err(FormatError::Changed),
    }
}

fn layout(program: &Program) -> String {
    let mut parts = Vec::new();
    let mut previous: Option<&Item> = None;
    for item in &program.items {
        if let Some(before) = previous {
            parts.push(if constants_kept_together(before, item) {
                Doc::HardLine
            } else {
                Doc::BlankLine
            });
        }
        parts.push(item_doc(item));
        previous = Some(item);
    }
    if previous.is_some() {
        parts.push(Doc::HardLine);
    }
    print(&concat(parts))
}

fn constants_kept_together(before: &Item, after: &Item) -> bool {
    matches!((before, after), (Item::Const(a), Item::Const(b)) if !blank_between(a.span, b.span))
}

fn blank_between(before: Span, after: Span) -> bool {
    after.line > before.end_line + 1
}

fn item_doc(item: &Item) -> Doc {
    match item {
        Item::Struct(record) => lines_in_braces(
            format!("struct {}", record.name.text),
            record
                .fields
                .iter()
                .map(|(name, ty)| text(format!("{}: {}", name.text, render_type(ty)))),
        ),
        Item::Enum(choice) => lines_in_braces(
            format!("enum {}", choice.name.text),
            choice.variants.iter().map(variant_doc),
        ),
        Item::Const(constant) => concat([
            text(format!(
                "{} {} = ",
                local_keyword(constant.mutable),
                constant.name.text
            )),
            expr_doc(&constant.value),
            text(";"),
        ]),
        Item::Function(function) => function_doc(function),
    }
}

fn local_keyword(mutable: bool) -> &'static str {
    if mutable { "var" } else { "let" }
}

fn variant_doc(variant: &VariantDef) -> Doc {
    if variant.payload.is_empty() {
        return text(variant.name.text.clone());
    }
    concat([
        text(variant.name.text.clone()),
        listed(
            Brackets::ROUND,
            variant
                .payload
                .iter()
                .map(|ty| text(render_type(ty)))
                .collect(),
        ),
    ])
}

fn lines_in_braces(head: String, lines: impl Iterator<Item = Doc>) -> Doc {
    let lines: Vec<Doc> = lines
        .map(|line| concat([Doc::HardLine, group(line), text(",")]))
        .collect();
    if lines.is_empty() {
        return text(head + " {}");
    }
    concat([
        text(head + " {"),
        nest(concat(lines)),
        Doc::HardLine,
        text("}"),
    ])
}

fn function_doc(function: &FnDef) -> Doc {
    let params = function
        .params
        .iter()
        .map(|param| {
            text(format!(
                "{}{}: {}",
                mode_prefix(param.mode),
                param.name.text,
                render_type(&param.ty)
            ))
        })
        .collect();
    let result = function
        .ret
        .as_ref()
        .map(|ty| format!(" -> {}", render_type(ty)))
        .unwrap_or_default();
    concat([
        text(format!("function {}", function.name.text)),
        listed(Brackets::PARAMETERS, params),
        text(result + " "),
        block_doc(&function.body),
    ])
}

struct Brackets {
    open: &'static str,
    close: &'static str,
    padded: bool,
    trailing_comma: bool,
    breaks_when_empty: bool,
}

impl Brackets {
    const ROUND: Brackets = Brackets {
        open: "(",
        close: ")",
        padded: false,
        trailing_comma: false,
        breaks_when_empty: false,
    };
    const PARAMETERS: Brackets = Brackets {
        breaks_when_empty: true,
        ..Brackets::ROUND
    };
    const SQUARE: Brackets = Brackets {
        open: "[",
        close: "]",
        padded: false,
        trailing_comma: true,
        breaks_when_empty: false,
    };
    const SPACED_CURLY: Brackets = Brackets {
        open: " {",
        close: "}",
        padded: true,
        trailing_comma: true,
        breaks_when_empty: false,
    };
}

fn listed(brackets: Brackets, items: Vec<Doc>) -> Doc {
    let edge = || {
        if brackets.padded {
            Doc::Line
        } else {
            Doc::SoftLine
        }
    };
    if items.is_empty() {
        return if brackets.breaks_when_empty {
            group(concat([text(brackets.open), edge(), text(brackets.close)]))
        } else {
            text(format!("{}{}", brackets.open, brackets.close))
        };
    }
    let mut inner = vec![edge()];
    for (at, item) in items.into_iter().enumerate() {
        if at > 0 {
            inner.extend([text(","), Doc::Line]);
        }
        inner.push(item);
    }
    if brackets.trailing_comma {
        inner.push(Doc::IfBroken(","));
    }
    group(concat([
        text(brackets.open),
        nest(concat(inner)),
        edge(),
        text(brackets.close),
    ]))
}

fn block_doc(block: &Block) -> Doc {
    if block.stmts.is_empty() {
        return text("{}");
    }
    concat([
        text("{"),
        nest(one_per_line(
            block.stmts.iter().map(|stmt| (stmt.span, stmt_doc(stmt))),
        )),
        Doc::HardLine,
        text("}"),
    ])
}

fn one_per_line(entries: impl Iterator<Item = (Span, Doc)>) -> Doc {
    let mut parts = Vec::new();
    let mut previous: Option<Span> = None;
    for (span, doc) in entries {
        parts.push(match previous {
            Some(before) if blank_between(before, span) => Doc::BlankLine,
            _ => Doc::HardLine,
        });
        parts.push(doc);
        previous = Some(span);
    }
    concat(parts)
}

fn stmt_doc(stmt: &Stmt) -> Doc {
    deep(|| match &stmt.kind {
        StmtKind::Let {
            mutable,
            name,
            ty,
            value,
            ..
        } => {
            let ty = ty
                .as_ref()
                .map(|ty| format!(": {}", render_type(ty)))
                .unwrap_or_default();
            concat([
                text(format!("{} {}{ty} = ", local_keyword(*mutable), name.text)),
                expr_doc(value),
                text(";"),
            ])
        }
        StmtKind::Assign { target, value } => {
            concat([expr_doc(target), text(" = "), expr_doc(value), text(";")])
        }
        StmtKind::Return(None) => text("return;"),
        StmtKind::Return(Some(value)) => concat([text("return "), expr_doc(value), text(";")]),
        StmtKind::If { arms, otherwise } => if_doc(arms, otherwise.as_ref()),
        StmtKind::While { cond, body } => headed("while ", cond, block_doc(body)),
        StmtKind::For { var, iter, body } => {
            headed(&format!("for {} in ", var.text), iter, block_doc(body))
        }
        StmtKind::Match { scrutinee, cases } => match_doc(scrutinee, cases),
        StmtKind::Expr(value) => concat([expr_doc(value), text(";")]),
    })
}

fn if_doc(arms: &[(Expr, Block)], otherwise: Option<&Block>) -> Doc {
    let mut parts = Vec::new();
    for (at, (condition, body)) in arms.iter().enumerate() {
        let keyword = if at == 0 { "if " } else { " else if " };
        parts.push(headed(keyword, condition, block_doc(body)));
    }
    if let Some(body) = otherwise {
        parts.extend([text(" else "), block_doc(body)]);
    }
    concat(parts)
}

fn headed(keyword: &str, header: &Expr, block: Doc) -> Doc {
    concat([
        group(concat([text(keyword), header_doc(header), Doc::Line])),
        block,
    ])
}

fn match_doc(scrutinee: &Expr, cases: &[Case]) -> Doc {
    if cases.is_empty() {
        return headed("match ", scrutinee, text("{}"));
    }
    let cases = cases.iter().map(|case| {
        (
            case.span,
            concat([
                text(format!("{} => ", render_pattern(&case.pattern))),
                block_doc(&case.body),
            ]),
        )
    });
    let body = concat([
        text("{"),
        nest(one_per_line(cases)),
        Doc::HardLine,
        text("}"),
    ]);
    headed("match ", scrutinee, body)
}

fn header_doc(expr: &Expr) -> Doc {
    if record_on_the_surface(expr) {
        concat([text("("), expr_doc(expr), text(")")])
    } else {
        expr_doc(expr)
    }
}

fn record_on_the_surface(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Record { .. } => true,
        ExprKind::Unary { operand, .. } => record_on_the_surface(operand),
        ExprKind::Binary { left, right, .. } => {
            record_on_the_surface(left) || record_on_the_surface(right)
        }
        ExprKind::Field { base, .. } | ExprKind::Index { base, .. } | ExprKind::Try(base) => {
            record_on_the_surface(base)
        }
        _ => false,
    }
}

const OR: u8 = 1;
const AND: u8 = 2;
const NOT: u8 = 3;
const COMPARE: u8 = 4;
const SUM: u8 = 5;
const TERM: u8 = 6;
const NEGATE: u8 = 7;
const POSTFIX: u8 = 8;

fn binding(op: BinOp) -> u8 {
    match op {
        BinOp::Logic(Logic::Or) => OR,
        BinOp::Logic(Logic::And) => AND,
        BinOp::Equality(_) | BinOp::Compare(_) => COMPARE,
        BinOp::Arith(Arith::Add | Arith::Sub) => SUM,
        BinOp::Arith(Arith::Mul | Arith::Div | Arith::Rem) => TERM,
    }
}

fn precedence(expr: &Expr) -> u8 {
    match &expr.kind {
        ExprKind::Binary { op, .. } => binding(*op),
        ExprKind::Unary { op: UnOp::Not, .. } => NOT,
        ExprKind::Unary { op: UnOp::Neg, .. } => NEGATE,
        _ => POSTFIX,
    }
}

fn operand_doc(expr: &Expr, at_least: u8) -> Doc {
    if precedence(expr) < at_least {
        concat([text("("), expr_doc(expr), text(")")])
    } else {
        expr_doc(expr)
    }
}

fn expr_doc(expr: &Expr) -> Doc {
    deep(|| match &expr.kind {
        ExprKind::Lit(lit) => text(render_lit(lit)),
        ExprKind::Name(name) | ExprKind::Constant(name) => text(name.text.clone()),
        ExprKind::Unary { op, operand } => unary_doc(*op, operand),
        ExprKind::Binary { op, left, right } => binary_doc(*op, left, right),
        ExprKind::Field { base, name } => {
            concat([operand_doc(base, POSTFIX), text(format!(".{}", name.text))])
        }
        ExprKind::Index { base, index } => concat([
            operand_doc(base, POSTFIX),
            text("["),
            expr_doc(index),
            text("]"),
        ]),
        ExprKind::Try(base) => concat([operand_doc(base, POSTFIX), text("?")]),
        ExprKind::Call { callee, args } => concat([
            text(callee.text.clone()),
            listed(
                Brackets::ROUND,
                args.iter()
                    .map(|arg| concat([text(mode_prefix(arg.mode)), expr_doc(&arg.value)]))
                    .collect(),
            ),
        ]),
        ExprKind::Record { name, fields } => concat([
            text(name.text.clone()),
            listed(
                Brackets::SPACED_CURLY,
                fields
                    .iter()
                    .map(|(field, value)| {
                        concat([text(format!("{}: ", field.text)), expr_doc(value)])
                    })
                    .collect(),
            ),
        ]),
        ExprKind::None => text(NONE),
        ExprKind::Wrapped { wrapper, value } => concat([
            text(wrapper.name()),
            listed(Brackets::ROUND, vec![expr_doc(value)]),
        ]),
        ExprKind::Variant {
            choice,
            option,
            args,
        } => {
            let option_path = text(format!("{}.{}", choice.text, option.text));
            if args.is_empty() {
                option_path
            } else {
                concat([
                    option_path,
                    listed(Brackets::ROUND, args.iter().map(expr_doc).collect()),
                ])
            }
        }
        ExprKind::List(items) => listed(Brackets::SQUARE, items.iter().map(expr_doc).collect()),
    })
}

fn unary_doc(op: UnOp, operand: &Expr) -> Doc {
    match op {
        UnOp::Not => concat([text("not "), operand_doc(operand, NOT)]),
        UnOp::Neg => {
            let sign = if precedence(operand) >= NEGATE && starts_with_sign_or_digit(operand) {
                "- "
            } else {
                "-"
            };
            concat([text(sign), operand_doc(operand, NEGATE)])
        }
    }
}

fn starts_with_sign_or_digit(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Lit(Lit::Int(_) | Lit::Float(_)) => true,
        ExprKind::Unary { op: UnOp::Neg, .. } => true,
        ExprKind::Field { base, .. } | ExprKind::Index { base, .. } | ExprKind::Try(base) => {
            precedence(base) >= POSTFIX && starts_with_sign_or_digit(base)
        }
        _ => false,
    }
}

fn binary_doc(op: BinOp, left: &Expr, right: &Expr) -> Doc {
    let level = binding(op);
    let chains = level != COMPARE;
    let mut rights = vec![(op, right)];
    let mut leftmost = left;
    while let ExprKind::Binary { op, left, right } = &leftmost.kind
        && chains
        && binding(*op) == level
    {
        rights.push((*op, right));
        leftmost = left;
    }
    rights.reverse();
    let left_at_least = if level == COMPARE { level + 1 } else { level };
    let rest = rights.into_iter().flat_map(|(op, operand)| {
        [
            Doc::Line,
            text(format!("{} ", op.symbol())),
            operand_doc(operand, level + 1),
        ]
    });
    group(concat([
        operand_doc(leftmost, left_at_least),
        nest(concat(rest.collect::<Vec<_>>())),
    ]))
}
