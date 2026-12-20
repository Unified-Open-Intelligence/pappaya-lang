use std::fmt;
use std::mem;
use std::sync::Arc;

use pappaya_resolved::{ChoiceShape, Handle, RecordShape, SameTypes, Wrapper};
use pappaya_syntax::ast::NONE;
use pappaya_syntax::{deep, quote};

use crate::Halt;
use crate::host::Stream;

pub struct Items(Arc<Vec<Value>>);

impl Items {
    pub fn as_slice(&self) -> &[Value] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn capacity(&self) -> usize {
        self.0.capacity()
    }

    pub(crate) fn capacity_once_unshared(&self) -> usize {
        if self.is_shared() {
            self.len()
        } else {
            self.capacity()
        }
    }

    fn is_shared(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }

    fn unshared_mut(&mut self) -> &mut Vec<Value> {
        #[cfg(test)]
        if self.is_shared() {
            tally::items_copied(self.len());
        }
        Arc::make_mut(&mut self.0)
    }

    fn moved_or_cloned(&mut self, slot: usize) -> Value {
        match Arc::get_mut(&mut self.0) {
            Some(items) => items[slot].used_up(),
            None => self.0[slot].clone(),
        }
    }

    fn unless_shared(&mut self) -> Vec<Value> {
        Arc::get_mut(&mut self.0).map(mem::take).unwrap_or_default()
    }
}

impl Clone for Items {
    fn clone(&self) -> Items {
        Items(Arc::clone(&self.0))
    }
}

impl fmt::Debug for Items {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_slice().fmt(f)
    }
}

#[derive(Debug)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Unit,
    List(Items),
    Record {
        shape: Arc<RecordShape>,
        fields: Vec<Value>,
    },
    Choice {
        shape: Arc<ChoiceShape>,
        option: usize,
        values: Vec<Value>,
    },
    Option(Option<Box<Value>>),
    Result(Result<Box<Value>, Box<Value>>),
    Handle(Handle),
}

pub(crate) const fn wide(count: usize) -> u128 {
    count as u128
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Price {
    pub(crate) weight: u128,
    pub(crate) largest_buffer: u128,
}

impl Price {
    pub(crate) fn of_weight(weight: u128) -> Price {
        Price {
            weight,
            largest_buffer: 0,
        }
    }

    pub(crate) fn of_copy(weight: u128) -> Price {
        Price::of_weight(weight)
    }

    pub(crate) fn of_text(payload: u128) -> Price {
        Price {
            weight: Value::text_weight(payload),
            largest_buffer: payload,
        }
    }
}

impl Value {
    pub(crate) const BYTES: u128 = wide(size_of::<Value>());

    pub(crate) fn text_weight(bytes: u128) -> u128 {
        Value::BYTES.saturating_add(bytes)
    }

    pub(crate) fn weight(&self) -> u128 {
        let mut total: u128 = 0;
        let mut pending = vec![self];
        while let Some(value) = pending.pop() {
            total = total.saturating_add(match value {
                Value::Str(text) => Value::text_weight(wide(text.len())),
                _ => Value::BYTES,
            });
            match value {
                Value::List(items) => pending.extend(items.as_slice()),
                Value::Record { fields: items, .. } | Value::Choice { values: items, .. } => {
                    pending.extend(items);
                }
                Value::Option(Some(inner)) | Value::Result(Ok(inner) | Err(inner)) => {
                    pending.push(inner);
                }
                _ => {}
            }
        }
        total
    }
}

impl Clone for Value {
    fn clone(&self) -> Self {
        #[cfg(test)]
        tally::value_cloned();
        deep(|| match self {
            Value::Int(n) => Value::Int(*n),
            Value::Float(x) => Value::Float(*x),
            Value::Bool(b) => Value::Bool(*b),
            Value::Str(s) => Value::Str(s.clone()),
            Value::Unit => Value::Unit,
            Value::List(items) => Value::List(items.clone()),
            Value::Record { shape, fields } => Value::Record {
                shape: shape.clone(),
                fields: fields.clone(),
            },
            Value::Choice {
                shape,
                option,
                values,
            } => Value::Choice {
                shape: shape.clone(),
                option: *option,
                values: values.clone(),
            },
            Value::Option(carried) => Value::Option(carried.clone()),
            Value::Result(carried) => Value::Result(carried.clone()),
            Value::Handle(handle) => Value::Handle(*handle),
        })
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        self.equals(other, &mut SameTypes::default())
    }
}

impl Drop for Value {
    fn drop(&mut self) {
        let mut pending = self.take_inner_values_not_shared();
        while let Some(mut value) = pending.pop() {
            pending.append(&mut value.take_inner_values_not_shared());
        }
    }
}

fn all_equal(values: &[Value], others: &[Value], proven: &mut SameTypes) -> bool {
    values.len() == others.len()
        && values
            .iter()
            .zip(others)
            .all(|(value, other)| value.equals(other, proven))
}

impl Value {
    fn take_inner_values_not_shared(&mut self) -> Vec<Value> {
        match self {
            Value::List(items) => items.unless_shared(),
            Value::Record { fields: items, .. } | Value::Choice { values: items, .. } => {
                mem::take(items)
            }
            Value::Option(Some(carried)) | Value::Result(Ok(carried) | Err(carried)) => {
                vec![carried.used_up()]
            }
            Value::Int(_)
            | Value::Float(_)
            | Value::Bool(_)
            | Value::Str(_)
            | Value::Unit
            | Value::Option(None)
            | Value::Handle(_) => Vec::new(),
        }
    }

    pub fn list_of(items: Vec<Value>) -> Value {
        Value::List(Items(Arc::new(items)))
    }

    pub fn some(value: Value) -> Value {
        Value::Option(Some(Box::new(value)))
    }

    pub fn optional(value: Option<Value>) -> Value {
        Value::Option(value.map(Box::new))
    }

    pub fn ok(value: Value) -> Value {
        Value::Result(Ok(Box::new(value)))
    }

    pub fn err(value: Value) -> Value {
        Value::Result(Err(Box::new(value)))
    }

    pub(crate) fn int(&self) -> Result<i64, Halt> {
        match self {
            Value::Int(n) => Ok(*n),
            other => Err(other.mistyped("an Int")),
        }
    }

    pub(crate) fn float(&self) -> Result<f64, Halt> {
        match self {
            Value::Float(x) => Ok(*x),
            other => Err(other.mistyped("a Float")),
        }
    }

    pub(crate) fn bool(&self) -> Result<bool, Halt> {
        match self {
            Value::Bool(b) => Ok(*b),
            other => Err(other.mistyped("a Bool")),
        }
    }

    pub(crate) fn text(&self) -> Result<&str, Halt> {
        match self {
            Value::Str(text) => Ok(text),
            other => Err(other.mistyped("a String")),
        }
    }

    pub(crate) fn handle_of(&self, kind: Handle) -> Result<Handle, Halt> {
        match self {
            Value::Handle(handle) if *handle == kind => Ok(kind),
            other => Err(other.mistyped(kind.name())),
        }
    }

    pub(crate) fn stream(&self) -> Result<Stream, Halt> {
        match self {
            Value::Handle(Handle::Stdout) => Ok(Stream::Stdout),
            Value::Handle(Handle::Stderr) => Ok(Stream::Stderr),
            other => Err(other.mistyped("Stdout or Stderr")),
        }
    }

    pub(crate) fn items(&self) -> Result<&[Value], Halt> {
        match self {
            Value::List(items) => Ok(items.as_slice()),
            other => Err(other.mistyped("a List")),
        }
    }

    pub(crate) fn list(&self) -> Result<&Items, Halt> {
        match self {
            Value::List(items) => Ok(items),
            other => Err(other.mistyped("a List")),
        }
    }

    pub(crate) fn items_mut(&mut self) -> Result<&mut Vec<Value>, Halt> {
        match self {
            Value::List(items) => Ok(items.unshared_mut()),
            other => Err(other.mistyped("a List")),
        }
    }

    pub(crate) fn moved_or_cloned_item(&mut self, slot: usize) -> Result<Value, Halt> {
        match self {
            Value::List(items) => Ok(items.moved_or_cloned(slot)),
            other => Err(other.mistyped("a List")),
        }
    }

    pub(crate) fn used_up(&mut self) -> Value {
        mem::replace(self, Value::Unit)
    }

    pub(crate) fn into_field(mut self, position: usize) -> Result<Value, Halt> {
        match &mut self {
            Value::Record { fields, .. } if position < fields.len() => {
                Ok(fields.swap_remove(position))
            }
            other => Err(other.mistyped(&format!("a record with a field at {position}"))),
        }
    }

    pub(crate) fn field_mut(&mut self, position: usize) -> Result<&mut Value, Halt> {
        if !matches!(self, Value::Record { fields, .. } if position < fields.len()) {
            return Err(self.mistyped(&format!("a record with a field at {position}")));
        }
        match self {
            Value::Record { fields, .. } => Ok(&mut fields[position]),
            other => Err(other.mistyped("a record")),
        }
    }

    pub(crate) fn into_ok(mut self) -> Result<Result<Value, Value>, Halt> {
        match &mut self {
            Value::Result(Ok(carried)) => Ok(Ok(carried.used_up())),
            Value::Result(Err(_)) => Ok(Err(self)),
            other => Err(other.mistyped("a Result")),
        }
    }

    fn mistyped(&self, wanted: &str) -> Halt {
        Halt::Malformed(format!(
            "this program was not proven by the checker: a value should be {wanted}, but it is {self}"
        ))
    }
}

fn write_list(f: &mut fmt::Formatter<'_>, open: &str, items: &[Value], close: &str) -> fmt::Result {
    write!(f, "{open}")?;
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            write!(f, ", ")?;
        }
        write!(f, "{item}")?;
    }
    write!(f, "{close}")
}

fn write_wrapped(f: &mut fmt::Formatter<'_>, wrapper: Wrapper, carried: &Value) -> fmt::Result {
    write!(f, "{}({carried})", wrapper.name())
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        deep(|| self.write_to(f))
    }
}

impl Value {
    fn equals(&self, other: &Value, proven: &mut SameTypes) -> bool {
        deep(|| match (self, other) {
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Unit, Value::Unit) => true,
            (Value::List(a), Value::List(b)) => all_equal(a.as_slice(), b.as_slice(), proven),
            (
                Value::Record { shape, fields },
                Value::Record {
                    shape: other_shape,
                    fields: other_fields,
                },
            ) => {
                (Arc::ptr_eq(shape, other_shape) || shape.same_type(other_shape, proven))
                    && all_equal(fields, other_fields, proven)
            }
            (
                Value::Choice {
                    shape,
                    option,
                    values,
                },
                Value::Choice {
                    shape: other_shape,
                    option: other_option,
                    values: other_values,
                },
            ) => {
                option == other_option
                    && (Arc::ptr_eq(shape, other_shape) || shape.same_type(other_shape, proven))
                    && all_equal(values, other_values, proven)
            }
            (Value::Option(None), Value::Option(None)) => true,
            (Value::Option(Some(a)), Value::Option(Some(b)))
            | (Value::Result(Ok(a)), Value::Result(Ok(b)))
            | (Value::Result(Err(a)), Value::Result(Err(b))) => a.equals(b, proven),
            (Value::Handle(a), Value::Handle(b)) => a == b,
            _ => false,
        })
    }

    fn write_to(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{n}"),
            Value::Float(x) => write!(f, "{x:?}"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Str(s) => write!(f, "{}", quote(s)),
            Value::Unit => write!(f, "()"),
            Value::List(items) => write_list(f, "[", items.as_slice(), "]"),
            Value::Record { shape, fields } if fields.is_empty() => {
                write!(f, "{} {{}}", shape.name())
            }
            Value::Record { shape, fields } => {
                write!(f, "{} {{ ", shape.name())?;
                for (index, (field, value)) in shape.fields().zip(fields).enumerate() {
                    if index > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{field}: {value}")?;
                }
                write!(f, " }}")
            }
            Value::Choice {
                shape,
                option,
                values,
            } => {
                let option = shape.option(*option).ok_or(fmt::Error)?;
                let name = format!("{}.{option}", shape.name());
                if values.is_empty() {
                    write!(f, "{name}")
                } else {
                    write_list(f, &format!("{name}("), values, ")")
                }
            }
            Value::Option(None) => write!(f, "{NONE}"),
            Value::Option(Some(carried)) => write_wrapped(f, Wrapper::Some, carried),
            Value::Result(Ok(carried)) => write_wrapped(f, Wrapper::Ok, carried),
            Value::Result(Err(carried)) => write_wrapped(f, Wrapper::Err, carried),
            Value::Handle(handle) => write!(f, "{}", handle.name()),
        }
    }
}

#[cfg(test)]
pub(crate) mod tally {
    use std::cell::Cell;

    thread_local! {
        static ITEMS_COPIED: Cell<usize> = const { Cell::new(0) };
        static VALUES_CLONED: Cell<usize> = const { Cell::new(0) };
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) struct Tally {
        pub(crate) items_copied: usize,
        pub(crate) values_cloned: usize,
    }

    pub(crate) fn items_copied(count: usize) {
        ITEMS_COPIED.set(ITEMS_COPIED.get() + count);
    }

    pub(crate) fn value_cloned() {
        VALUES_CLONED.set(VALUES_CLONED.get() + 1);
    }

    pub(crate) fn counted<T>(work: impl FnOnce() -> T) -> (T, Tally) {
        ITEMS_COPIED.set(0);
        VALUES_CLONED.set(0);
        let done = work();
        let tally = Tally {
            items_copied: ITEMS_COPIED.replace(0),
            values_cloned: VALUES_CLONED.replace(0),
        };
        (done, tally)
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::Value;

    const DEPTH: usize = 100_000;
    const SMALL_STACK: usize = 128 * 1024;

    fn deep_list() -> Value {
        let mut value = Value::list_of(Vec::new());
        for _ in 0..DEPTH {
            value = Value::list_of(vec![value]);
        }
        value
    }

    fn dropped_on_a_small_stack(name: &str, values: Vec<Value>) {
        thread::Builder::new()
            .name(name.to_string())
            .stack_size(SMALL_STACK)
            .spawn(move || values.into_iter().for_each(drop))
            .expect("the thread starts")
            .join()
            .expect("the values drop without overflowing the stack");
    }

    #[test]
    fn a_value_can_be_sent_and_shared_across_threads() {
        fn sent_and_shared<T: Send + Sync>() {}
        sent_and_shared::<Value>();
    }

    #[test]
    fn a_deep_list_no_other_value_holds_drops_on_a_small_stack() {
        dropped_on_a_small_stack(
            "a_deep_list_no_other_value_holds_drops_on_a_small_stack",
            vec![deep_list()],
        );
    }

    #[test]
    fn the_last_owner_of_a_shared_deep_list_drops_it_on_a_small_stack() {
        let first = deep_list();
        let second = first.clone();
        dropped_on_a_small_stack(
            "the_last_owner_of_a_shared_deep_list_drops_it_on_a_small_stack",
            vec![first, second],
        );
    }
}
