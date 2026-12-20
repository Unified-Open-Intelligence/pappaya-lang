use std::fs;
use std::path::Path;

const TOOLCHAIN_FILE: &str = "../../rust-toolchain.toml";
const TABLE: &str = "toolchain";
const KEY: &str = "channel";

fn unquoted(name: &str) -> &str {
    let name = name.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = name
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner;
        }
    }
    name
}

fn table_name(header: &str) -> Option<&str> {
    let inside = header.strip_prefix('[')?;
    if inside.starts_with('[') {
        return Some("");
    }
    let (name, rest) = inside.split_once(']')?;
    let rest = rest.trim();
    (rest.is_empty() || rest.starts_with('#')).then(|| unquoted(name))
}

fn after_value(rest: &str) -> Result<(), String> {
    let rest = rest.trim();
    if rest.is_empty() || rest.starts_with('#') {
        Ok(())
    } else {
        Err(format!("{KEY} has {rest:?} after its string"))
    }
}

fn escaped(code: &mut std::str::Chars<'_>, digits: usize) -> Result<char, String> {
    let hex: String = code.by_ref().take(digits).collect();
    u32::from_str_radix(&hex, 16)
        .ok()
        .filter(|_| hex.len() == digits)
        .and_then(char::from_u32)
        .ok_or_else(|| format!("{KEY} has a bad escape \\u{hex}"))
}

fn basic_string(body: &str) -> Result<String, String> {
    let mut value = String::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                after_value(chars.as_str())?;
                return Ok(value);
            }
            '\\' => value.push(match chars.next() {
                Some('b') => '\u{8}',
                Some('t') => '\t',
                Some('n') => '\n',
                Some('f') => '\u{c}',
                Some('r') => '\r',
                Some('"') => '"',
                Some('\\') => '\\',
                Some('u') => escaped(&mut chars, 4)?,
                Some('U') => escaped(&mut chars, 8)?,
                other => return Err(format!("{KEY} has an unknown escape {other:?}")),
            }),
            c => value.push(c),
        }
    }
    Err(format!("{KEY}'s string has no closing quote on its line"))
}

fn literal_string(body: &str) -> Result<String, String> {
    let (value, rest) = body
        .split_once('\'')
        .ok_or_else(|| format!("{KEY}'s string has no closing quote on its line"))?;
    after_value(rest)?;
    Ok(value.to_string())
}

fn string_value(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.starts_with("\"\"\"") || raw.starts_with("'''") {
        return Err(format!(
            "{KEY} is a multi-line string; write it on one line, such as \"1.100.1\""
        ));
    }
    if let Some(body) = raw.strip_prefix('"') {
        basic_string(body)
    } else if let Some(body) = raw.strip_prefix('\'') {
        literal_string(body)
    } else {
        Err(format!(
            "{KEY} must be a TOML string, such as \"1.100.1\" or '1.100.1'; it is {raw}"
        ))
    }
}

fn pinned_channel(text: &str) -> Result<String, String> {
    let mut table = None;
    let mut found = None;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            table = Some(
                table_name(line).ok_or_else(|| format!("cannot read the table header {line}"))?,
            );
            continue;
        }
        if table != Some(TABLE) {
            continue;
        }
        let Some((key, raw)) = line.split_once('=') else {
            continue;
        };
        if unquoted(key) != KEY {
            continue;
        }
        if found.is_some() {
            return Err(format!("[{TABLE}] sets {KEY} twice"));
        }
        found = Some(string_value(raw)?);
    }
    found.ok_or_else(|| format!("there is no {KEY} in a [{TABLE}] table"))
}

fn is_release(named: &str) -> bool {
    let parts: Vec<&str> = named.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

fn main() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("Cargo sets CARGO_MANIFEST_DIR");
    let toolchain = Path::new(&manifest).join(TOOLCHAIN_FILE);
    let text = fs::read_to_string(&toolchain)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", toolchain.display()));
    let release = pinned_channel(&text)
        .unwrap_or_else(|problem| panic!("{}: {problem}", toolchain.display()));
    if !is_release(&release) {
        panic!(
            "{}: [{TABLE}].{KEY} is {release:?}; it must be a release such as \"1.100.1\"",
            toolchain.display()
        );
    }
    let host = std::env::var("TARGET").expect("Cargo sets TARGET");
    println!("cargo::rerun-if-changed={}", toolchain.display());
    println!("cargo::rustc-env=PAPPAYA_PINNED_RELEASE={release}");
    println!("cargo::rustc-env=PAPPAYA_HOST={host}");
}
