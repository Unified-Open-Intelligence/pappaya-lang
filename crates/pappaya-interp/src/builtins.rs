use pappaya_diag::Span;
use pappaya_resolved::{Builtin, Handle};

use crate::io::IoContext;
use crate::value::{Price, Value, wide};
use crate::{Abort, Halt, Reason};

fn strings<'t>(parts: impl Iterator<Item = &'t str> + Clone) -> Value {
    let mut items = Vec::with_capacity(parts.clone().count());
    items.extend(parts.map(|part| Value::Str(part.to_string())));
    Value::list_of(items)
}

fn characters(text: &str) -> Value {
    strings(one_character_pieces(text))
}

fn split(text: &str, separator: &str) -> Value {
    if separator.is_empty() {
        characters(text)
    } else {
        strings(text.split(separator))
    }
}

fn parse_int(source: &str) -> Option<i64> {
    let digits = source.strip_prefix('-').unwrap_or(source);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    source.parse().ok()
}

fn byte_at(source: &str, character: usize) -> usize {
    source
        .char_indices()
        .nth(character)
        .map_or(source.len(), |(at, _)| at)
}

fn slice(source: &str, start: i64, stop: i64) -> Option<&str> {
    let length = source.chars().count();
    let in_range = |n: i64| usize::try_from(n).ok().filter(|n| *n <= length);
    match (in_range(start), in_range(stop)) {
        (Some(start), Some(stop)) if start <= stop => {
            Some(&source[byte_at(source, start)..byte_at(source, stop)])
        }
        _ => None,
    }
}

fn substring(source: &str, start: i64, stop: i64, span: Span) -> Result<Value, Abort> {
    match slice(source, start, stop) {
        Some(part) => Ok(Value::Str(part.to_string())),
        None => Err(Abort::new(
            span,
            Reason::NoPart {
                from: start,
                to: stop,
                characters: source.chars().count(),
            },
        )),
    }
}

fn joined(items: &[Value], separator: &str) -> Result<Value, Halt> {
    let texts = items
        .iter()
        .map(Value::text)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::Str(texts.join(separator)))
}

fn item_at(items: &[Value], position: i64) -> Value {
    Value::optional(
        usize::try_from(position)
            .ok()
            .and_then(|position| items.get(position))
            .cloned(),
    )
}

fn is_one_digit(text: &str) -> bool {
    let mut chars = text.chars();
    matches!((chars.next(), chars.next()), (Some('0'..='9'), None))
}

fn count(length: usize) -> Result<Value, Halt> {
    i64::try_from(length)
        .map(Value::Int)
        .map_err(|_| Halt::Malformed(format!("a length of {length} does not fit in an Int")))
}

fn checked(result: Option<i64>) -> Value {
    Value::optional(result.map(Value::Int))
}

fn misapplied(builtin: Builtin, count: usize) -> Halt {
    Halt::Malformed(format!(
        "this program was not proven by the checker: {builtin:?} is called with {count} argument(s) it does not take"
    ))
}

const VALUE: u128 = Value::BYTES;
const LONGEST_INT: usize = "-9223372036854775808".len();
const SMALLEST_LIST_GROWTH: usize = 4;

fn argument(builtin: Builtin, args: &[Value], position: usize) -> Result<&Value, Halt> {
    args.get(position)
        .ok_or_else(|| misapplied(builtin, args.len()))
}

fn strings_price<'t>(parts: impl Iterator<Item = &'t str>) -> Price {
    let (weight, pieces, longest) =
        parts.fold((VALUE, 0u128, 0u128), |(weight, pieces, longest), part| {
            let bytes = wide(part.len());
            (
                weight.saturating_add(Value::text_weight(bytes)),
                pieces.saturating_add(1),
                longest.max(bytes),
            )
        });
    Price {
        weight,
        largest_buffer: pieces.saturating_mul(VALUE).max(longest),
    }
}

fn one_character_pieces(text: &str) -> impl Iterator<Item = &str> + Clone {
    text.char_indices()
        .map(move |(at, c)| &text[at..at + c.len_utf8()])
}

fn split_price(text: &str, separator: &str) -> Price {
    if separator.is_empty() {
        strings_price(one_character_pieces(text))
    } else {
        strings_price(text.split(separator))
    }
}

fn substring_price(source: &str, start: i64, stop: i64) -> Price {
    slice(source, start, stop).map_or(Price::of_weight(VALUE), |part| {
        Price::of_text(wide(part.len()))
    })
}

fn grown_capacity(length: usize, capacity: usize) -> Option<usize> {
    (length == capacity).then(|| length.saturating_mul(2).max(SMALLEST_LIST_GROWTH))
}

fn pushed_price(length: usize, capacity: usize) -> Price {
    Price {
        weight: VALUE,
        largest_buffer: grown_capacity(length, capacity)
            .map_or(0, |grown| wide(grown).saturating_mul(VALUE)),
    }
}

fn pushed(items: &mut Vec<Value>, item: Value) -> Result<(), Halt> {
    if let Some(grown) = grown_capacity(items.len(), items.capacity()) {
        items.try_reserve_exact(grown - items.len()).map_err(|_| {
            Halt::Malformed(format!(
                "a list of {grown} items does not fit in one allocation"
            ))
        })?;
    }
    items.push(item);
    Ok(())
}

fn failed_write_price(path: &str) -> Price {
    Price {
        weight: Value::text_weight(wide(path.len())).saturating_add(2 * VALUE),
        largest_buffer: VALUE,
    }
}

fn joined_price(text_bytes: u128, gaps: u128, separator_bytes: u128) -> Price {
    Price::of_text(text_bytes.saturating_add(separator_bytes.saturating_mul(gaps)))
}

fn join_price(items: &[Value], separator: &str) -> Result<Price, Halt> {
    let text_bytes = items.iter().try_fold(0u128, |total, item| {
        Ok::<u128, Halt>(total.saturating_add(wide(item.text()?.len())))
    })?;
    let gaps = wide(items.len().saturating_sub(1));
    Ok(joined_price(text_bytes, gaps, wide(separator.len())))
}

fn lowered_bytes(text: &str) -> u128 {
    if text.is_ascii() {
        return wide(text.len());
    }
    text.chars()
        .flat_map(char::to_lowercase)
        .fold(0u128, |total, c| total.saturating_add(wide(c.len_utf8())))
}

enum Casing {
    Cased,
    Uncased,
    Ignorable,
}

fn sigma_lowered_to_medial(probe: &str) -> bool {
    probe.to_lowercase().chars().nth(1) == Some('σ')
}

fn casing(c: char) -> Casing {
    match c {
        'Σ' => Casing::Cased,
        '\'' | '.' | ':' | '^' | '`' => Casing::Ignorable,
        ascii if ascii.is_ascii_alphabetic() => Casing::Cased,
        ascii if ascii.is_ascii() => Casing::Uncased,
        other => probed_casing(other),
    }
}

fn probed_casing(c: char) -> Casing {
    let followed_by_cased = sigma_lowered_to_medial(&format!("AΣ{c}"));
    let seen_through = sigma_lowered_to_medial(&format!("AΣ{c}A"));
    match (followed_by_cased, seen_through) {
        (true, _) => Casing::Cased,
        (false, true) => Casing::Ignorable,
        (false, false) => Casing::Uncased,
    }
}

fn cased_beyond(mut chars: impl Iterator<Item = char>) -> bool {
    chars
        .find_map(|c| match casing(c) {
            Casing::Ignorable => None,
            Casing::Cased => Some(true),
            Casing::Uncased => Some(false),
        })
        .unwrap_or(false)
}

fn lowered_sigma(text: &str, at: usize) -> char {
    let before = text[..at].chars().rev();
    let after = text[at + 'Σ'.len_utf8()..].chars();
    match cased_beyond(before) && !cased_beyond(after) {
        true => 'ς',
        false => 'σ',
    }
}

fn exact_text(bytes: u128) -> Result<String, Halt> {
    let mut text = String::new();
    usize::try_from(bytes)
        .ok()
        .and_then(|capacity| text.try_reserve_exact(capacity).ok())
        .ok_or_else(|| {
            Halt::Malformed(format!(
                "a text of {bytes} bytes does not fit in one allocation"
            ))
        })?;
    Ok(text)
}

fn lowered(text: &str) -> Result<String, Halt> {
    let mut lowered = exact_text(lowered_bytes(text))?;
    if text.is_ascii() {
        lowered.push_str(text);
        lowered.make_ascii_lowercase();
        return Ok(lowered);
    }
    for (at, c) in text.char_indices() {
        match c {
            'Σ' => lowered.push(lowered_sigma(text, at)),
            other => lowered.extend(other.to_lowercase()),
        }
    }
    Ok(lowered)
}

fn item_weight(items: &[Value], position: i64) -> u128 {
    usize::try_from(position)
        .ok()
        .and_then(|position| items.get(position))
        .map_or(0, Value::weight)
}

fn optional_int_weight(result: Option<i64>) -> u128 {
    if result.is_some() { 2 * VALUE } else { VALUE }
}

pub(crate) fn price_before_call(builtin: Builtin, args: &[Value]) -> Result<Option<Price>, Halt> {
    let value = |position| argument(builtin, args, position);
    let text = |position| value(position)?.text();
    let int = |position| value(position)?.int();
    let price = match builtin {
        Builtin::Chars => strings_price(one_character_pieces(text(0)?)),
        Builtin::SplitWords => strings_price(text(0)?.split_whitespace()),
        Builtin::Split => split_price(text(0)?, text(1)?),
        Builtin::Join => join_price(value(0)?.items()?, text(1)?)?,
        Builtin::Substring => substring_price(text(0)?, int(1)?, int(2)?),
        Builtin::Trim => Price::of_text(wide(text(0)?.trim().len())),
        Builtin::ToLower => Price::of_text(lowered_bytes(text(0)?)),
        Builtin::ToString => Price::of_text(wide(LONGEST_INT)),
        Builtin::Get => {
            Price::of_copy(VALUE.saturating_add(item_weight(value(0)?.items()?, int(1)?)))
        }
        Builtin::ParseInt => Price::of_weight(optional_int_weight(parse_int(text(0)?))),
        Builtin::CheckedAdd => Price::of_weight(optional_int_weight(int(0)?.checked_add(int(1)?))),
        Builtin::CheckedSub => Price::of_weight(optional_int_weight(int(0)?.checked_sub(int(1)?))),
        Builtin::CheckedMul => Price::of_weight(optional_int_weight(int(0)?.checked_mul(int(1)?))),
        Builtin::WriteFile => {
            value(0)?.handle_of(Handle::Fs)?;
            let file_path = text(1)?;
            text(2)?;
            failed_write_price(file_path)
        }
        Builtin::RenameFile => {
            value(0)?.handle_of(Handle::Fs)?;
            let (from, to) = (text(1)?, text(2)?);
            failed_write_price(if from.len() < to.len() { to } else { from })
        }
        Builtin::TextLength
        | Builtin::ListLength
        | Builtin::Contains
        | Builtin::StartsWith
        | Builtin::IsDigit
        | Builtin::Min
        | Builtin::Max
        | Builtin::Abs
        | Builtin::Clamp
        | Builtin::Print
        | Builtin::Write => Price::of_weight(VALUE),
        Builtin::Push => {
            let items = value(0)?.list()?;
            pushed_price(items.len(), items.capacity_once_unshared())
        }
        Builtin::ReadLine | Builtin::ReadAll | Builtin::ReadFile => return Ok(None),
    };
    Ok(Some(price))
}

pub(crate) fn call_builtin(
    builtin: Builtin,
    args: &mut [Value],
    span: Span,
    io: &mut IoContext<'_>,
) -> Result<Value, Halt> {
    use Value::{Bool, Int, Str};
    let value = match (builtin, args) {
        (Builtin::TextLength, [text]) => count(text.text()?.chars().count())?,
        (Builtin::ListLength, [list]) => count(list.items()?.len())?,
        (Builtin::Chars, [text]) => characters(text.text()?),
        (Builtin::SplitWords, [text]) => strings(text.text()?.split_whitespace()),
        (Builtin::Split, [text, separator]) => split(text.text()?, separator.text()?),
        (Builtin::Join, [list, separator]) => joined(list.items()?, separator.text()?)?,
        (Builtin::Contains, [text, part]) => Bool(text.text()?.contains(part.text()?)),
        (Builtin::StartsWith, [text, prefix]) => Bool(text.text()?.starts_with(prefix.text()?)),
        (Builtin::Substring, [text, start, stop]) => {
            substring(text.text()?, start.int()?, stop.int()?, span)?
        }
        (Builtin::ToLower, [text]) => Str(lowered(text.text()?)?),
        (Builtin::Trim, [text]) => Str(text.text()?.trim().to_string()),
        (Builtin::IsDigit, [text]) => Bool(is_one_digit(text.text()?)),
        (Builtin::ParseInt, [text]) => checked(parse_int(text.text()?)),
        (Builtin::ToString, [number]) => Str(number.int()?.to_string()),
        (Builtin::Get, [list, position]) => item_at(list.items()?, position.int()?),
        (Builtin::CheckedAdd, [a, b]) => checked(a.int()?.checked_add(b.int()?)),
        (Builtin::CheckedSub, [a, b]) => checked(a.int()?.checked_sub(b.int()?)),
        (Builtin::CheckedMul, [a, b]) => checked(a.int()?.checked_mul(b.int()?)),
        (Builtin::Min, [a, b]) => Int(a.int()?.min(b.int()?)),
        (Builtin::Max, [a, b]) => Int(a.int()?.max(b.int()?)),
        (Builtin::Abs, [number]) => Int(number
            .int()?
            .checked_abs()
            .ok_or_else(|| Abort::new(span, Reason::AbsoluteOverflow))?),
        (Builtin::Clamp, [number, low, high]) => {
            Int(low.int()?.max(number.int()?.min(high.int()?)))
        }
        (Builtin::Push, [list, item]) => {
            pushed(list.items_mut()?, item.used_up())?;
            Value::Unit
        }
        (Builtin::ReadLine, [input]) => io.read_line(input.handle_of(Handle::Stdin)?)?,
        (Builtin::ReadAll, [input]) => io.read_all(input.handle_of(Handle::Stdin)?)?,
        (Builtin::Print, [stream, text]) => {
            io.write(stream.stream()?, &format!("{}\n", text.text()?), span)?
        }
        (Builtin::Write, [stream, text]) => io.write(stream.stream()?, text.text()?, span)?,
        (Builtin::ReadFile, [fs, path]) => io.read_file(fs.handle_of(Handle::Fs)?, path.text()?)?,
        (Builtin::WriteFile, [fs, path, text]) => {
            io.write_file(fs.handle_of(Handle::Fs)?, path.text()?, text.text()?)?
        }
        (Builtin::RenameFile, [fs, from, to]) => {
            io.rename_file(fs.handle_of(Handle::Fs)?, from.text()?, to.text()?)?
        }
        (builtin, args) => return Err(misapplied(builtin, args.len())),
    };
    Ok(value)
}

#[cfg(test)]
mod tests {
    use pappaya_check::check;
    use pappaya_check::resolved::{Builtin, Handle};
    use pappaya_diag::Span;
    use pappaya_syntax::parse;

    use super::{VALUE, call_builtin, exact_text, joined_price, lowered, price_before_call};
    use crate::Halt;
    use crate::eval::steps_for;
    use crate::host::MemoryHost;
    use crate::io::IoContext;
    use crate::value::{Price, Value, wide};

    const TEXTS: &[&str] = &[
        "",
        "a",
        "  two  words here ",
        "a,b,,c,",
        "\u{130}",
        "\u{130}STANBUL \u{3a3}\u{3a3}",
        "\u{212a}elvin \u{1e9e}",
        "-9223372036854775808",
        "12x",
    ];
    const SEPARATORS: &[&str] = &["", ",", "  ", "\u{130}", "zz"];
    const INTS: &[i64] = &[i64::MIN, -1, 0, 1, 3, i64::MAX];

    #[derive(Debug, PartialEq)]
    enum Pricing {
        Exact,
        Bound,
        AfterTheRead,
    }

    fn pricing(builtin: Builtin) -> Pricing {
        match builtin {
            Builtin::TextLength
            | Builtin::ListLength
            | Builtin::Chars
            | Builtin::SplitWords
            | Builtin::Split
            | Builtin::Join
            | Builtin::Contains
            | Builtin::StartsWith
            | Builtin::Substring
            | Builtin::ToLower
            | Builtin::Trim
            | Builtin::IsDigit
            | Builtin::ParseInt
            | Builtin::Push
            | Builtin::Get
            | Builtin::CheckedAdd
            | Builtin::CheckedSub
            | Builtin::CheckedMul
            | Builtin::Min
            | Builtin::Max
            | Builtin::Abs
            | Builtin::Clamp
            | Builtin::Print
            | Builtin::Write => Pricing::Exact,
            Builtin::ToString | Builtin::WriteFile | Builtin::RenameFile => Pricing::Bound,
            Builtin::ReadLine | Builtin::ReadAll | Builtin::ReadFile => Pricing::AfterTheRead,
        }
    }

    fn text(value: &str) -> Value {
        Value::Str(value.to_string())
    }

    fn texts() -> Value {
        Value::list_of(TEXTS.iter().copied().map(text).collect())
    }

    fn calls() -> Vec<(Builtin, Vec<Value>)> {
        let mut calls = Vec::new();
        for &one in TEXTS {
            for builtin in [
                Builtin::TextLength,
                Builtin::Chars,
                Builtin::SplitWords,
                Builtin::ToLower,
                Builtin::Trim,
                Builtin::IsDigit,
                Builtin::ParseInt,
            ] {
                calls.push((builtin, vec![text(one)]));
            }
            for &separator in SEPARATORS {
                for builtin in [Builtin::Split, Builtin::Contains, Builtin::StartsWith] {
                    calls.push((builtin, vec![text(one), text(separator)]));
                }
                calls.push((Builtin::Join, vec![texts(), text(separator)]));
            }
            let length = i64::try_from(one.chars().count()).expect("a short text");
            for (start, stop) in [
                (0, length),
                (0, 0),
                (length, length),
                (1.min(length), length),
            ] {
                calls.push((
                    Builtin::Substring,
                    vec![text(one), Value::Int(start), Value::Int(stop)],
                ));
            }
            calls.push((
                Builtin::WriteFile,
                vec![Value::Handle(Handle::Fs), text(one), text(one)],
            ));
            calls.push((
                Builtin::RenameFile,
                vec![Value::Handle(Handle::Fs), text(one), text(one)],
            ));
            for builtin in [Builtin::Print, Builtin::Write] {
                calls.push((builtin, vec![Value::Handle(Handle::Stdout), text(one)]));
            }
        }
        calls.push((Builtin::Join, vec![Value::list_of(Vec::new()), text(",")]));
        for &a in INTS {
            calls.push((Builtin::ToString, vec![Value::Int(a)]));
            calls.push((Builtin::Get, vec![texts(), Value::Int(a)]));
            if a != i64::MIN {
                calls.push((Builtin::Abs, vec![Value::Int(a)]));
            }
            for &b in INTS {
                for builtin in [
                    Builtin::CheckedAdd,
                    Builtin::CheckedSub,
                    Builtin::CheckedMul,
                    Builtin::Min,
                    Builtin::Max,
                ] {
                    calls.push((builtin, vec![Value::Int(a), Value::Int(b)]));
                }
                calls.push((
                    Builtin::Clamp,
                    vec![Value::Int(a), Value::Int(b), Value::Int(i64::MAX)],
                ));
            }
        }
        calls.push((Builtin::ListLength, vec![texts()]));
        calls.push((Builtin::Push, vec![texts(), text("added")]));
        calls.push((
            Builtin::Push,
            vec![Value::list_of(Vec::new()), text("first")],
        ));
        calls.push((Builtin::Push, vec![list_of(3, 4), text("into room")]));
        calls.push((
            Builtin::WriteFile,
            vec![Value::Handle(Handle::Fs), text(&"p".repeat(100)), text("")],
        ));
        for (from, to) in [
            ("p".repeat(100), String::new()),
            (String::new(), "p".repeat(100)),
        ] {
            calls.push((
                Builtin::RenameFile,
                vec![Value::Handle(Handle::Fs), text(&from), text(&to)],
            ));
        }
        calls
    }

    fn list_of(length: usize, capacity: usize) -> Value {
        let mut items = Vec::with_capacity(capacity);
        items.extend((0..length).map(|_| Value::Unit));
        assert_eq!(items.capacity(), capacity);
        Value::list_of(items)
    }

    fn called(builtin: Builtin, args: &mut [Value]) -> Value {
        let program = check(&parse("function main() {}").expect("parses")).expect("checks");
        let mut host = MemoryHost::default();
        let mut io = IoContext {
            host: &mut host,
            io_error: program.io_error(),
        };
        call_builtin(builtin, args, Span::file_start(), &mut io).expect("does not abort")
    }

    fn capacity_of(list: &Value) -> usize {
        match list {
            Value::List(items) => items.capacity(),
            other => panic!("{other} is not a list"),
        }
    }

    fn largest_of(values: &[Value]) -> u128 {
        values.iter().map(largest_buffer_made).max().unwrap_or(0)
    }

    fn largest_buffer_made(made: &Value) -> u128 {
        match made {
            Value::Str(text) => wide(text.capacity()),
            Value::List(items) => largest_of(items.as_slice()).max(wide(items.capacity()) * VALUE),
            Value::Option(Some(carried)) | Value::Result(Ok(carried) | Err(carried)) => {
                largest_buffer_made(carried)
            }
            Value::Record { fields: items, .. } | Value::Choice { values: items, .. } => {
                largest_of(items).max(wide(items.capacity()) * VALUE)
            }
            _ => 0,
        }
    }

    fn copies_existing(builtin: Builtin) -> bool {
        match builtin {
            Builtin::Get | Builtin::WriteFile | Builtin::RenameFile => true,
            Builtin::TextLength
            | Builtin::ListLength
            | Builtin::Chars
            | Builtin::SplitWords
            | Builtin::Split
            | Builtin::Join
            | Builtin::Contains
            | Builtin::StartsWith
            | Builtin::Substring
            | Builtin::ToLower
            | Builtin::Trim
            | Builtin::IsDigit
            | Builtin::ParseInt
            | Builtin::ToString
            | Builtin::Push
            | Builtin::CheckedAdd
            | Builtin::CheckedSub
            | Builtin::CheckedMul
            | Builtin::Min
            | Builtin::Max
            | Builtin::Abs
            | Builtin::Clamp
            | Builtin::ReadLine
            | Builtin::ReadAll
            | Builtin::Print
            | Builtin::Write
            | Builtin::ReadFile => false,
        }
    }

    #[test]
    fn every_result_weighs_its_price_or_no_more_than_its_named_bound() {
        let mut copied = Vec::new();
        for (builtin, mut args) in calls() {
            let price = price_before_call(builtin, &args)
                .expect("well typed")
                .expect("not a host read");
            let existing = largest_of(&args);
            let capacity_before = (builtin == Builtin::Push).then(|| capacity_of(&args[0]));
            let made = called(builtin, &mut args);
            let buffer = match builtin {
                Builtin::Push => {
                    let after = capacity_of(&args[0]);
                    if Some(after) == capacity_before {
                        0
                    } else {
                        wide(after) * VALUE
                    }
                }
                _ => largest_buffer_made(&made),
            };
            let weight = made.weight();
            let ceiling = match copies_existing(builtin) {
                true => {
                    if buffer > price.largest_buffer {
                        copied.push(builtin);
                    }
                    existing.max(price.largest_buffer)
                }
                false => price.largest_buffer,
            };
            assert!(
                buffer <= ceiling,
                "{builtin:?} made a buffer of {buffer}, over {ceiling}"
            );
            match pricing(builtin) {
                Pricing::Exact => assert_eq!(weight, price.weight, "{builtin:?} on {args:?}"),
                Pricing::Bound => assert!(
                    weight <= price.weight,
                    "{builtin:?} made {weight}, over {}",
                    price.weight
                ),
                Pricing::AfterTheRead => panic!("{builtin:?} is priced after it reads"),
            }
        }
        for builtin in Builtin::ALL.into_iter().filter(|&b| copies_existing(b)) {
            assert!(
                copied.contains(&builtin),
                "no sample of {builtin:?} copied a buffer"
            );
        }
    }

    #[test]
    fn a_push_is_priced_at_exactly_the_array_it_allocates() {
        let four_slots = 4 * VALUE;
        for (length, capacity, grown, admitted) in [
            (2, 2, Some(4), true),
            (3, 4, None, true),
            (9, 9, Some(18), false),
            (0, 0, Some(4), true),
        ] {
            let mut args = vec![list_of(length, capacity), Value::Unit];
            let price = price_before_call(Builtin::Push, &args)
                .expect("well typed")
                .expect("prepaid");
            let slots = grown.unwrap_or(0);
            assert_eq!(
                price,
                Price {
                    weight: VALUE,
                    largest_buffer: wide(slots) * VALUE
                },
                "({length}, {capacity})"
            );
            assert_eq!(
                steps_for(price, four_slots).is_some(),
                admitted,
                "({length}, {capacity})"
            );
            called(Builtin::Push, &mut args);
            assert_eq!(
                capacity_of(&args[0]),
                grown.unwrap_or(capacity),
                "({length}, {capacity})"
            );
        }
    }

    #[test]
    fn a_push_onto_a_shared_list_is_priced_at_the_array_its_own_copy_grows_to() {
        let four_slots = 4 * VALUE;
        let shared = list_of(3, 4);
        let mut args = vec![shared.clone(), Value::Unit];
        let price = price_before_call(Builtin::Push, &args)
            .expect("well typed")
            .expect("prepaid");
        assert_eq!(
            price,
            Price {
                weight: VALUE,
                largest_buffer: 6 * VALUE
            }
        );
        assert_eq!(steps_for(price, four_slots), None);
        assert_eq!(steps_for(price, 6 * VALUE), Some(0));
        called(Builtin::Push, &mut args);
        assert_eq!(capacity_of(&args[0]), 6);
        assert_eq!(args[0].items().expect("a list").len(), 4);
        assert_eq!(shared.items().expect("a list").len(), 3);
        assert_eq!(capacity_of(&shared), 4);
    }

    #[test]
    fn a_failed_write_file_allocates_one_value_for_its_payload_and_copies_its_path() {
        let mut args = vec![Value::Handle(Handle::Fs), text("a"), text("")];
        let price = price_before_call(Builtin::WriteFile, &args)
            .expect("well typed")
            .expect("prepaid");
        assert_eq!(price.largest_buffer, VALUE);
        let made = called(Builtin::WriteFile, &mut args);
        assert_eq!(
            (largest_buffer_made(&made), made.weight()),
            (VALUE, price.weight)
        );
    }

    #[test]
    fn to_lower_is_built_at_its_exact_length_and_keeps_rusts_final_sigma() {
        for (upper, lower) in [
            (
                "\u{39f}\u{394}\u{39f}\u{3a3}",
                "\u{3bf}\u{3b4}\u{3bf}\u{3c2}",
            ),
            (
                "\u{3a3}\u{39f}\u{3a6}\u{39f}\u{3a3}",
                "\u{3c3}\u{3bf}\u{3c6}\u{3bf}\u{3c2}",
            ),
            (
                "\u{39f}\u{3a3}\u{39f} \u{39f}\u{3a3}.",
                "\u{3bf}\u{3c3}\u{3bf} \u{3bf}\u{3c2}.",
            ),
            ("\u{130}", "i\u{307}"),
            ("ABCDEFGHI", "abcdefghi"),
        ] {
            let made = lowered(upper).expect("fits");
            assert_eq!(
                (made.as_str(), made.capacity()),
                (lower, lower.len()),
                "{upper}"
            );
        }
    }

    #[test]
    fn to_lower_agrees_with_str_to_lowercase_around_a_sigma() {
        for c in (0..0x2100).filter_map(char::from_u32) {
            for sample in [
                format!("A\u{3a3}{c}"),
                format!("A\u{3a3}{c}B"),
                format!("A\u{3a3}{c}{c}B"),
                format!("{c}\u{3a3}"),
                format!("A{c}\u{3a3}"),
                format!("A{c}{c}\u{3a3}"),
                format!("{c}A\u{3a3}"),
            ] {
                let made = lowered(&sample).expect("fits");
                assert_eq!(made, sample.to_lowercase(), "{sample:?}");
                assert_eq!(made.capacity(), made.len(), "{sample:?}");
            }
        }
    }

    #[test]
    fn a_text_too_large_for_one_allocation_is_a_halt_not_a_panic() {
        assert_eq!(exact_text(3).map(|text| text.capacity()), Ok(3));
        let past_one_allocation = wide(isize::MAX.unsigned_abs()) + 1;
        for bytes in [past_one_allocation, u128::MAX] {
            assert_eq!(
                exact_text(bytes),
                Err(Halt::Malformed(format!(
                    "a text of {bytes} bytes does not fit in one allocation"
                )))
            );
        }
    }

    #[test]
    fn a_to_lower_is_checked_at_its_exact_length() {
        let price = price_before_call(Builtin::ToLower, &[text("ABCDEFGHI")])
            .expect("well typed")
            .expect("prepaid");
        assert_eq!(price, Price::of_text(9));
        let sixteen_bytes = 16;
        assert_eq!(steps_for(price, sixteen_bytes), Some(0));
        assert_eq!(steps_for(Price::of_text(17), sixteen_bytes), None);
    }

    #[test]
    fn every_built_in_priced_before_it_runs_is_sampled() {
        let calls = calls();
        for builtin in Builtin::ALL {
            assert_eq!(
                calls.iter().any(|(sampled, _)| *sampled == builtin),
                pricing(builtin) != Pricing::AfterTheRead,
                "{builtin:?}"
            );
        }
    }

    #[test]
    fn only_the_three_host_reads_are_measured_after_they_arrive() {
        for builtin in [Builtin::ReadLine, Builtin::ReadAll, Builtin::ReadFile] {
            assert_eq!(
                price_before_call(builtin, &[Value::Unit, text("p")]),
                Ok(None)
            );
        }
    }

    #[test]
    fn a_substring_that_aborts_is_priced_at_one_value() {
        let args = [text(&"a".repeat(2048)), Value::Int(5), Value::Int(1)];
        assert_eq!(
            price_before_call(Builtin::Substring, &args),
            Ok(Some(Price::of_weight(VALUE)))
        );
    }

    fn join_of(pieces: Vec<&str>, separator: usize) -> Price {
        let parts = Value::list_of(pieces.into_iter().map(text).collect());
        price_before_call(Builtin::Join, &[parts, text(&"x".repeat(separator))])
            .expect("well typed")
            .expect("prepaid")
    }

    fn one_byte_pieces_and(count: usize, last: [&'static str; 2]) -> Vec<&'static str> {
        let mut pieces = vec!["x"; count];
        pieces.extend(last);
        pieces
    }

    #[test]
    fn a_join_is_billed_its_weight_and_refused_only_past_one_allocation() {
        let largest_on_32_bits = u128::from(i32::MAX.unsigned_abs());
        let largest_on_64_bits = u128::from(i64::MAX.unsigned_abs());
        let steps = |price: Price| u64::try_from(price.weight / 1024).expect("small");

        let fits = join_of(one_byte_pieces_and(32_767, ["", ""]), 65_535);
        assert_eq!(fits.largest_buffer, largest_on_32_bits);
        assert_eq!(fits.weight, largest_on_32_bits + VALUE);
        assert_eq!(steps_for(fits, largest_on_32_bits), Some(steps(fits)));

        let one_more = join_of(one_byte_pieces_and(32_767, ["x", ""]), 65_535);
        assert_eq!(one_more.largest_buffer, largest_on_32_bits + 1);
        assert_eq!(steps_for(one_more, largest_on_32_bits), None);

        let four_gib = join_of(vec!["x"; 65_536], 65_536);
        assert_eq!(
            four_gib,
            joined_price(wide(65_536), wide(65_535), wide(65_536))
        );
        assert_eq!(four_gib.largest_buffer, 1u128 << 32);
        assert_eq!(four_gib.weight, (1u128 << 32) + VALUE);
        assert_eq!(steps_for(four_gib, largest_on_32_bits), None);
        assert_eq!(steps_for(four_gib, largest_on_64_bits), Some(4_194_304));
    }
}
