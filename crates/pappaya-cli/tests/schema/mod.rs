use regex::Regex;
use serde_json::{Map, Number, Value};

pub const DRAFT: &str = "https://json-schema.org/draft/2020-12/schema";
const ROOT: &str = "#";
const DEFINITIONS: &str = "#/$defs/";
const ROOT_ONLY: [&str; 3] = ["$schema", "title", "$defs"];
const KEYWORDS: [&str; 16] = [
    "$ref",
    "type",
    "const",
    "enum",
    "pattern",
    "minLength",
    "minimum",
    "minItems",
    "required",
    "properties",
    "additionalProperties",
    "items",
    "oneOf",
    "allOf",
    "if",
    "then",
];
const TYPES: [&str; 7] = [
    "null", "boolean", "string", "object", "array", "number", "integer",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    UnknownKeyword,
    BadOperand,
    NoDefinition,
    ThenWithoutIf,
    OtherDraft,
    NotASchema,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable {
    pub at: String,
    pub keyword: String,
    pub why: Why,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    Type,
    Const,
    Enum,
    Pattern,
    MinLength,
    Minimum,
    MinItems,
    Required(String),
    Additional(String),
    OneOf(usize),
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub at: String,
    pub fault: Fault,
}

pub struct Schema {
    root: Value,
}

impl Schema {
    pub fn new(root: Value) -> Result<Schema, Vec<Unreadable>> {
        let mut unreadable = Vec::new();
        if root.get("$schema").and_then(Value::as_str) != Some(DRAFT) {
            unreadable.push(reason(ROOT, "$schema", Why::OtherDraft));
        }
        read_schema(&root, ROOT, &mut unreadable);
        let schema = Schema { root };
        schema.unresolved_references(&schema.root, ROOT, &mut unreadable);
        if unreadable.is_empty() {
            Ok(schema)
        } else {
            Err(unreadable)
        }
    }

    pub fn problems(&self, value: &Value) -> Vec<Problem> {
        let mut found = Vec::new();
        self.check(&self.root, value, "", &mut found);
        found
    }

    pub fn problems_as(&self, definition: &str, value: &Value) -> Vec<Problem> {
        let mut found = Vec::new();
        let schema = self
            .definition(definition)
            .unwrap_or_else(|| panic!("the schema defines no `{definition}`"));
        self.check(schema, value, "", &mut found);
        found
    }

    fn definition(&self, name: &str) -> Option<&Value> {
        self.root.get("$defs").and_then(|defs| defs.get(name))
    }

    fn resolve(&self, reference: &str) -> Option<&Value> {
        reference
            .strip_prefix(DEFINITIONS)
            .and_then(|name| self.definition(name))
    }

    fn unresolved_references(&self, schema: &Value, at: &str, unreadable: &mut Vec<Unreadable>) {
        let Some(keywords) = schema.as_object() else {
            return;
        };
        if let Some(reference) = keywords.get("$ref")
            && reference
                .as_str()
                .and_then(|text| self.resolve(text))
                .is_none()
        {
            unreadable.push(reason(at, "$ref", Why::NoDefinition));
        }
        for (place, inner) in subschemas(keywords) {
            self.unresolved_references(inner, &format!("{at}/{place}"), unreadable);
        }
    }

    fn check(&self, schema: &Value, value: &Value, at: &str, found: &mut Vec<Problem>) {
        let keywords = match schema {
            Value::Bool(true) => return,
            Value::Object(keywords) => keywords,
            _ => return refuse(found, at, Fault::Refused),
        };
        for (keyword, rule) in keywords {
            self.apply(keywords, keyword, rule, value, at, found);
        }
    }

    fn passes(&self, schema: &Value, value: &Value) -> bool {
        let mut found = Vec::new();
        self.check(schema, value, "", &mut found);
        found.is_empty()
    }

    fn apply(
        &self,
        keywords: &Map<String, Value>,
        keyword: &str,
        rule: &Value,
        value: &Value,
        at: &str,
        found: &mut Vec<Problem>,
    ) {
        match keyword {
            "$ref" => {
                let target = rule
                    .as_str()
                    .and_then(|reference| self.resolve(reference))
                    .expect("references were resolved when the schema was read");
                self.check(target, value, at, found);
            }
            "type" => {
                if !names(rule).iter().any(|name| has_type(value, name)) {
                    refuse(found, at, Fault::Type);
                }
            }
            "const" => {
                if !same(value, rule) {
                    refuse(found, at, Fault::Const);
                }
            }
            "enum" => {
                if !listed(rule).iter().any(|allowed| same(value, allowed)) {
                    refuse(found, at, Fault::Enum);
                }
            }
            "pattern" => {
                if let Some(text) = value.as_str()
                    && !pattern(rule).is_some_and(|pattern| pattern.is_match(text))
                {
                    refuse(found, at, Fault::Pattern);
                }
            }
            "minLength" => {
                if let Some(text) = value.as_str()
                    && (text.chars().count() as u64) < bound(rule)
                {
                    refuse(found, at, Fault::MinLength);
                }
            }
            "minimum" => {
                if let Some(number) = value.as_f64()
                    && number < rule.as_f64().expect("a minimum is a number")
                {
                    refuse(found, at, Fault::Minimum);
                }
            }
            "minItems" => {
                if let Some(items) = value.as_array()
                    && (items.len() as u64) < bound(rule)
                {
                    refuse(found, at, Fault::MinItems);
                }
            }
            "required" => {
                if let Some(object) = value.as_object() {
                    for name in names(rule) {
                        if !object.contains_key(&name) {
                            refuse(found, at, Fault::Required(name));
                        }
                    }
                }
            }
            "properties" => {
                if let Some(object) = value.as_object() {
                    for (name, inner) in rule.as_object().expect("properties is an object") {
                        if let Some(field) = object.get(name) {
                            self.check(inner, field, &format!("{at}/{name}"), found);
                        }
                    }
                }
            }
            "additionalProperties" => {
                if let Some(object) = value.as_object() {
                    let declared = keywords.get("properties").and_then(Value::as_object);
                    for (name, field) in object {
                        if !declared.is_some_and(|declared| declared.contains_key(name))
                            && !self.passes(rule, field)
                        {
                            refuse(found, at, Fault::Additional(name.clone()));
                        }
                    }
                }
            }
            "items" => {
                if let Some(items) = value.as_array() {
                    for (index, item) in items.iter().enumerate() {
                        self.check(rule, item, &format!("{at}/{index}"), found);
                    }
                }
            }
            "oneOf" => {
                let matched = listed(rule)
                    .iter()
                    .filter(|inner| self.passes(inner, value))
                    .count();
                if matched != 1 {
                    refuse(found, at, Fault::OneOf(matched));
                }
            }
            "allOf" => {
                for inner in listed(rule) {
                    self.check(inner, value, at, found);
                }
            }
            "if" => {
                if let Some(then) = keywords.get("then")
                    && self.passes(rule, value)
                {
                    self.check(then, value, at, found);
                }
            }
            _ => {}
        }
    }
}

pub fn same(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => same_number(left, right),
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(l, r)| same(l, r))
        }
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .all(|(name, l)| right.get(name).is_some_and(|r| same(l, r)))
        }
        _ => left == right,
    }
}

fn same_number(left: &Number, right: &Number) -> bool {
    match (whole(left), whole(right)) {
        (Some(left), Some(right)) => left == right,
        (None, None) => left.as_f64() == right.as_f64(),
        _ => false,
    }
}

fn whole(number: &Number) -> Option<i128> {
    if let Some(signed) = number.as_i64() {
        return Some(i128::from(signed));
    }
    if let Some(unsigned) = number.as_u64() {
        return Some(i128::from(unsigned));
    }
    let float = number.as_f64()?;
    let exact = float.fract() == 0.0 && float.abs() < 2f64.powi(64);
    exact.then_some(float as i128)
}

fn reason(at: &str, keyword: &str, why: Why) -> Unreadable {
    Unreadable {
        at: at.to_string(),
        keyword: keyword.to_string(),
        why,
    }
}

fn refuse(found: &mut Vec<Problem>, at: &str, fault: Fault) {
    found.push(Problem {
        at: at.to_string(),
        fault,
    });
}

fn bound(rule: &Value) -> u64 {
    rule.as_u64().expect("a bound is a whole number")
}

fn pattern(rule: &Value) -> Option<Regex> {
    rule.as_str().and_then(|text| Regex::new(text).ok())
}

fn names(rule: &Value) -> Vec<String> {
    match rule {
        Value::String(name) => vec![name.clone()],
        Value::Array(list) => list
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn listed(rule: &Value) -> &[Value] {
    rule.as_array().map_or(&[], Vec::as_slice)
}

fn has_type(value: &Value, name: &str) -> bool {
    match name {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "string" => value.is_string(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "number" => value.is_number(),
        "integer" => value
            .as_number()
            .is_some_and(|number| whole(number).is_some()),
        _ => false,
    }
}

fn is_schema(value: &Value) -> bool {
    value.is_boolean() || value.is_object()
}

fn distinct_texts(rule: &Value) -> bool {
    rule.as_array().is_some_and(|list| {
        list.iter().all(Value::is_string)
            && list
                .iter()
                .enumerate()
                .all(|(at, name)| !list[..at].contains(name))
    })
}

fn operand_fits(keyword: &str, rule: &Value) -> bool {
    match keyword {
        "$schema" | "title" | "$ref" => rule.is_string(),
        "$defs" | "properties" => rule
            .as_object()
            .is_some_and(|inner| inner.values().all(is_schema)),
        "type" => match rule {
            Value::Array(list) => {
                !list.is_empty()
                    && list
                        .iter()
                        .all(|name| name.as_str().is_some_and(|name| TYPES.contains(&name)))
                    && distinct_texts(rule)
            }
            name => name.as_str().is_some_and(|name| TYPES.contains(&name)),
        },
        "const" => true,
        "enum" => rule.as_array().is_some_and(|list| !list.is_empty()),
        "pattern" => pattern(rule).is_some(),
        "minLength" | "minItems" => rule.is_u64(),
        "minimum" => rule.is_number(),
        "required" => distinct_texts(rule),
        "additionalProperties" | "items" | "if" | "then" => is_schema(rule),
        "oneOf" | "allOf" => rule
            .as_array()
            .is_some_and(|list| !list.is_empty() && list.iter().all(is_schema)),
        _ => false,
    }
}

fn subschemas(keywords: &Map<String, Value>) -> Vec<(String, &Value)> {
    let mut inner = Vec::new();
    for (keyword, rule) in keywords {
        match keyword.as_str() {
            "properties" | "$defs" => {
                for (name, schema) in rule.as_object().into_iter().flatten() {
                    inner.push((format!("{keyword}/{name}"), schema));
                }
            }
            "oneOf" | "allOf" => {
                for (index, schema) in rule.as_array().into_iter().flatten().enumerate() {
                    inner.push((format!("{keyword}/{index}"), schema));
                }
            }
            "items" | "if" | "then" | "additionalProperties" => {
                inner.push((keyword.clone(), rule));
            }
            _ => {}
        }
    }
    inner
}

fn read_schema(schema: &Value, at: &str, unreadable: &mut Vec<Unreadable>) {
    let keywords = match schema {
        Value::Bool(_) => return,
        Value::Object(keywords) => keywords,
        _ => return unreadable.push(reason(at, "", Why::NotASchema)),
    };
    let mut unread: Vec<&str> = Vec::new();
    for (keyword, rule) in keywords {
        let known = KEYWORDS.contains(&keyword.as_str())
            || (at == ROOT && ROOT_ONLY.contains(&keyword.as_str()));
        if !known {
            unreadable.push(reason(at, keyword, Why::UnknownKeyword));
            unread.push(keyword);
        } else if !operand_fits(keyword, rule) {
            unreadable.push(reason(at, keyword, Why::BadOperand));
            unread.push(keyword);
        }
    }
    if keywords.contains_key("then") && !keywords.contains_key("if") {
        unreadable.push(reason(at, "then", Why::ThenWithoutIf));
    }
    for (place, inner) in subschemas(keywords) {
        let keyword = place.split('/').next().unwrap_or_default();
        if !unread.contains(&keyword) {
            read_schema(inner, &format!("{at}/{place}"), unreadable);
        }
    }
}
