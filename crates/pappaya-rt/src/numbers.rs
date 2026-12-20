use std::num::NonZeroU32;

use crate::abort::{Operation, Reason, Site, abort, sentence_site};
use crate::context::Cx;

#[inline]
fn overflow(left: i64, operation: Operation, right: i64, at: Site) -> ! {
    overflow_at(
        left,
        operation,
        right,
        [at.line, at.col, at.end_line, at.end_col],
        at.written_by,
    )
}

#[cold]
#[inline(never)]
fn overflow_at(
    left: i64,
    operation: Operation,
    right: i64,
    span: [u32; 4],
    written_by: Option<NonZeroU32>,
) -> ! {
    let [line, col, end_line, end_col] = span;
    abort(
        sentence_site(line, col, end_line, end_col, written_by),
        Reason::Overflow {
            left,
            operation,
            right,
        },
    )
}

#[cold]
#[inline(never)]
fn by_zero(at: Site) -> ! {
    abort(at, Reason::DivisionByZero)
}

#[inline]
pub fn add(a: i64, b: i64, at: Site) -> i64 {
    a.checked_add(b)
        .unwrap_or_else(|| overflow(a, Operation::Plus, b, at))
}

#[inline]
pub fn sub(a: i64, b: i64, at: Site) -> i64 {
    a.checked_sub(b)
        .unwrap_or_else(|| overflow(a, Operation::Minus, b, at))
}

#[inline]
pub fn mul(a: i64, b: i64, at: Site) -> i64 {
    a.checked_mul(b)
        .unwrap_or_else(|| overflow(a, Operation::Times, b, at))
}

#[inline]
pub fn div(a: i64, b: i64, at: Site) -> i64 {
    if b == 0 {
        by_zero(at);
    }
    a.checked_div(b)
        .unwrap_or_else(|| overflow(a, Operation::DividedBy, b, at))
}

#[inline]
pub fn rem(a: i64, b: i64, at: Site) -> i64 {
    if b == 0 {
        by_zero(at);
    }
    a.wrapping_rem(b)
}

#[inline]
pub fn neg(a: i64, at: Site) -> i64 {
    a.checked_neg()
        .unwrap_or_else(|| abort(at, Reason::NegativeOverflow))
}

#[inline]
pub fn checked_add(a: i64, b: i64, at: Site, cx: &mut Cx) -> Option<i64> {
    cx.check_depth(at);
    a.checked_add(b)
}

#[inline]
pub fn checked_sub(a: i64, b: i64, at: Site, cx: &mut Cx) -> Option<i64> {
    cx.check_depth(at);
    a.checked_sub(b)
}

#[inline]
pub fn checked_mul(a: i64, b: i64, at: Site, cx: &mut Cx) -> Option<i64> {
    cx.check_depth(at);
    a.checked_mul(b)
}

#[inline]
pub fn min(a: i64, b: i64, at: Site, cx: &mut Cx) -> i64 {
    cx.check_depth(at);
    a.min(b)
}

#[inline]
pub fn max(a: i64, b: i64, at: Site, cx: &mut Cx) -> i64 {
    cx.check_depth(at);
    a.max(b)
}

#[inline]
pub fn abs(a: i64, at: Site, cx: &mut Cx) -> i64 {
    cx.check_depth(at);
    a.checked_abs()
        .unwrap_or_else(|| abort(at, Reason::AbsoluteOverflow))
}

#[inline]
pub fn clamp(x: i64, low: i64, high: i64, at: Site, cx: &mut Cx) -> i64 {
    cx.check_depth(at);
    low.max(x.min(high))
}
