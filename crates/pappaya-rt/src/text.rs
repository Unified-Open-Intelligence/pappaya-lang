use crate::abort::{Reason, Site, abort};
use crate::context::Cx;
use crate::list::List;

fn count(length: usize) -> i64 {
    i64::try_from(length).unwrap_or(i64::MAX)
}

#[inline]
fn slot(length: usize, index: i64, at: Site) -> usize {
    usize::try_from(index)
        .ok()
        .filter(|slot| *slot < length)
        .unwrap_or_else(|| {
            abort(
                at,
                Reason::NoItem {
                    position: index,
                    items: length,
                },
            )
        })
}

#[inline]
pub fn item<T>(list: &[T], index: i64, at: Site) -> &T {
    &list[slot(list.len(), index, at)]
}

#[inline]
pub fn item_mut<T>(list: &mut [T], index: i64, at: Site) -> &mut T {
    let found = slot(list.len(), index, at);
    &mut list[found]
}

#[inline]
pub fn take_item<T>(mut list: List<T>, index: i64, at: Site) -> T {
    let found = slot(list.len(), index, at);
    list.swap_remove(found)
}

#[inline]
pub fn concat(left: &str, right: &str) -> String {
    let mut joined = String::with_capacity(left.len() + right.len());
    joined.push_str(left);
    joined.push_str(right);
    joined
}

fn strings<'t>(parts: impl Iterator<Item = &'t str>) -> List<String> {
    parts.map(str::to_string).collect()
}

fn characters(text: &str) -> List<String> {
    text.chars().map(String::from).collect()
}

#[inline]
pub fn text_length(text: &str, at: Site, cx: &mut Cx) -> i64 {
    cx.check_depth(at);
    count(text.chars().count())
}

#[inline]
pub fn list_length<T>(list: &[T], at: Site, cx: &mut Cx) -> i64 {
    cx.check_depth(at);
    count(list.len())
}

pub fn chars(text: &str, at: Site, cx: &mut Cx) -> List<String> {
    cx.check_depth(at);
    characters(text)
}

pub fn split_words(text: &str, at: Site, cx: &mut Cx) -> List<String> {
    cx.check_depth(at);
    strings(text.split_whitespace())
}

pub fn split(text: &str, separator: &str, at: Site, cx: &mut Cx) -> List<String> {
    cx.check_depth(at);
    if separator.is_empty() {
        characters(text)
    } else {
        strings(text.split(separator))
    }
}

pub fn join(items: &[String], separator: &str, at: Site, cx: &mut Cx) -> String {
    cx.check_depth(at);
    items.join(separator)
}

pub fn contains(text: &str, part: &str, at: Site, cx: &mut Cx) -> bool {
    cx.check_depth(at);
    text.contains(part)
}

pub fn starts_with(text: &str, prefix: &str, at: Site, cx: &mut Cx) -> bool {
    cx.check_depth(at);
    text.starts_with(prefix)
}

pub fn substring(text: &str, start: i64, stop: i64, at: Site, cx: &mut Cx) -> String {
    cx.check_depth(at);
    let length = text.chars().count();
    let in_range = |n: i64| usize::try_from(n).ok().filter(|n| *n <= length);
    match (in_range(start), in_range(stop)) {
        (Some(first), Some(last)) if first <= last => {
            text.chars().skip(first).take(last - first).collect()
        }
        _ => abort(
            at,
            Reason::NoPart {
                from: start,
                to: stop,
                characters: length,
            },
        ),
    }
}

pub fn to_lower(text: &str, at: Site, cx: &mut Cx) -> String {
    cx.check_depth(at);
    text.to_lowercase()
}

pub fn trim(text: &str, at: Site, cx: &mut Cx) -> String {
    cx.check_depth(at);
    text.trim().to_string()
}

pub fn is_digit(text: &str, at: Site, cx: &mut Cx) -> bool {
    cx.check_depth(at);
    let mut found = text.chars();
    matches!((found.next(), found.next()), (Some('0'..='9'), None))
}

pub fn parse_int(text: &str, at: Site, cx: &mut Cx) -> Option<i64> {
    cx.check_depth(at);
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

pub fn to_string(number: i64, at: Site, cx: &mut Cx) -> String {
    cx.check_depth(at);
    number.to_string()
}

pub fn get<T: Clone>(list: &[T], index: i64, at: Site, cx: &mut Cx) -> Option<T> {
    cx.check_depth(at);
    usize::try_from(index)
        .ok()
        .and_then(|found| list.get(found))
        .cloned()
}

pub fn push<T>(list: &mut List<T>, value: T, at: Site, cx: &mut Cx) {
    cx.check_depth(at);
    list.push(value);
}
