use crate::legacy::worded_as_before;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Word(String),
    Int(String),
    Decimal(String),
    Text(String),
    BadText(String),
    Quoted(String),
    BadQuoted(String),
    BadNumber(String),
    BadWord(String),
    Open,
    Close,
    Comma,
    Semicolon,
    Colon,
    Other(char),
}

impl Tok {
    pub fn word(&self) -> Option<&str> {
        match self {
            Tok::Word(word) => Some(word),
            _ => None,
        }
    }

    pub fn is(&self, word: &str) -> bool {
        self.word() == Some(word)
    }

    pub fn spelled(&self) -> String {
        match self {
            Tok::Word(word) => word.clone(),
            Tok::Int(digits) | Tok::Decimal(digits) => digits.clone(),
            Tok::Text(text) => format!("\"{}\"", escape(text)),
            Tok::BadText(raw) | Tok::BadQuoted(raw) | Tok::BadNumber(raw) | Tok::BadWord(raw) => {
                raw.clone()
            }
            Tok::Quoted(name) => format!("'{name}'"),
            Tok::Open => "(".to_string(),
            Tok::Close => ")".to_string(),
            Tok::Comma => ",".to_string(),
            Tok::Semicolon => ";".to_string(),
            Tok::Colon => ":".to_string(),
            Tok::Other(c) => c.to_string(),
        }
    }
}

pub fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            other => out.push(other),
        }
    }
    out
}

pub fn lex(body: &str) -> Vec<Tok> {
    lex_starts(body).0
}

pub fn lex_starts(body: &str) -> (Vec<Tok>, Vec<usize>) {
    let (tokens, bounds) = lex_bounds(body);
    (tokens, bounds.into_iter().map(|(start, _)| start).collect())
}

pub fn lex_bounds(body: &str) -> (Vec<Tok>, Vec<(usize, usize)>) {
    let chars: Vec<char> = body.chars().collect();
    let mut tokens = Vec::new();
    let mut bounds = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let start = i;
        let before = tokens.len();
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_alphabetic() {
            i = word(&chars, i, &mut tokens);
        } else if c.is_ascii_digit() || (c == '-' && starts_number(&chars, i)) {
            i = number(&chars, i, &mut tokens);
        } else if c == '"' {
            i = text(&chars, i, &mut tokens);
        } else if c == '\'' {
            i = quoted(&chars, i, &mut tokens);
        } else if c == OPENING_CURLY && !worded_as_before() {
            i = curly_text(&chars, i, &mut tokens);
        } else if c.is_alphabetic() && !worded_as_before() {
            i = foreign_word(&chars, i, &mut tokens);
        } else {
            tokens.push(match c {
                '(' => Tok::Open,
                ')' => Tok::Close,
                ',' => Tok::Comma,
                ';' => Tok::Semicolon,
                ':' => Tok::Colon,
                other => Tok::Other(other),
            });
            i += 1;
        }
        bounds.resize(bounds.len() + tokens.len() - before, (start, i));
    }
    (tokens, bounds)
}

pub const OPENING_CURLY: char = '\u{201c}';
pub const CLOSING_CURLY: char = '\u{201d}';

fn curly_text(chars: &[char], start: usize, tokens: &mut Vec<Tok>) -> usize {
    let end = chars[start + 1..]
        .iter()
        .position(|c| *c == CLOSING_CURLY || *c == '\n')
        .map_or(chars.len(), |offset| start + 1 + offset + 1);
    tokens.push(Tok::BadText(chars[start..end].iter().collect()));
    end
}

fn foreign_word(chars: &[char], start: usize, tokens: &mut Vec<Tok>) -> usize {
    let mut i = start + 1;
    while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
        i += 1;
    }
    tokens.push(Tok::BadWord(chars[start..i].iter().collect()));
    i
}

fn starts_number(chars: &[char], i: usize) -> bool {
    let digit_next = chars.get(i + 1).is_some_and(char::is_ascii_digit);
    let free_before = i == 0 || !chars[i - 1].is_alphanumeric();
    digit_next && free_before
}

fn word(chars: &[char], start: usize, tokens: &mut Vec<Tok>) -> usize {
    let mut i = start;
    loop {
        while i < chars.len() && chars[i].is_ascii_alphanumeric() {
            i += 1;
        }
        let hyphen_word =
            chars.get(i) == Some(&'-') && chars.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic());
        if !hyphen_word {
            break;
        }
        i += 1;
    }
    let spelled: String = chars[start..i].iter().collect();
    if chars
        .get(i)
        .is_some_and(|c| c.is_alphanumeric() || *c == '_')
    {
        while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
            i += 1;
        }
        tokens.push(Tok::BadWord(chars[start..i].iter().collect()));
        return i;
    }
    tokens.push(Tok::Word(spelled.to_lowercase()));
    i
}

fn number(chars: &[char], start: usize, tokens: &mut Vec<Tok>) -> usize {
    let mut i = start + 1;
    while i < chars.len() && chars[i].is_ascii_digit() {
        i += 1;
    }
    let mut decimal = false;
    if chars.get(i) == Some(&'.') && chars.get(i + 1).is_some_and(char::is_ascii_digit) {
        decimal = true;
        i += 1;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
    }
    let spelled: String = chars[start..i].iter().collect();
    let glued = chars
        .get(i)
        .is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == '.');
    let comma_digit =
        chars.get(i) == Some(&',') && chars.get(i + 1).is_some_and(char::is_ascii_digit);
    if glued || comma_digit {
        while i < chars.len() && (chars[i].is_alphanumeric() || matches!(chars[i], '_' | '.' | ','))
        {
            i += 1;
        }
        tokens.push(Tok::BadNumber(chars[start..i].iter().collect()));
        return i;
    }
    tokens.push(if decimal {
        Tok::Decimal(spelled)
    } else {
        Tok::Int(spelled)
    });
    i
}

fn text(chars: &[char], start: usize, tokens: &mut Vec<Tok>) -> usize {
    let mut i = start + 1;
    let mut value = String::new();
    let mut good = true;
    while i < chars.len() {
        match chars[i] {
            '"' => {
                tokens.push(if good {
                    Tok::Text(value)
                } else {
                    Tok::BadText(chars[start..=i].iter().collect())
                });
                return i + 1;
            }
            '\\' => {
                match chars.get(i + 1) {
                    Some('n') => value.push('\n'),
                    Some('t') => value.push('\t'),
                    Some('"') => value.push('"'),
                    Some('\\') => value.push('\\'),
                    _ => good = false,
                }
                i += 2;
            }
            '\n' => {
                good = false;
                i += 1;
            }
            '\r' if matches!(chars.get(i + 1), None | Some('\n')) => {
                good = false;
                i += 1;
            }
            c => {
                value.push(c);
                i += 1;
            }
        }
    }
    tokens.push(Tok::BadText(chars[start..].iter().collect()));
    i
}

fn quoted(chars: &[char], start: usize, tokens: &mut Vec<Tok>) -> usize {
    match chars[start + 1..].iter().position(|c| *c == '\'') {
        Some(offset) => {
            let end = start + 1 + offset;
            let name: String = chars[start + 1..end].iter().collect();
            tokens.push(if is_strict_name(&name) {
                Tok::Quoted(name)
            } else {
                Tok::BadQuoted(chars[start..=end].iter().collect())
            });
            end + 1
        }
        None => {
            tokens.push(Tok::BadQuoted(chars[start..].iter().collect()));
            chars.len()
        }
    }
}

pub fn is_strict_name(name: &str) -> bool {
    let simple = |part: &str| {
        let mut chars = part.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    match name.split_once('.') {
        Some((kind, option)) => simple(kind) && simple(option),
        None => simple(name),
    }
}
