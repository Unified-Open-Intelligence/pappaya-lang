use crate::nesting::MAX_NESTING;
use pappaya_diag::{Code, Diagnostic, Span, diag};

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Function,
    Struct,
    Enum,
    Let,
    Var,
    Return,
    If,
    Else,
    While,
    For,
    In,
    Match,
    Inout,
    Sink,
    True,
    False,
    And,
    Or,
    Not,
    Ident(String),
    Underscore,
    Int(i64),
    Float(f64),
    Str(String),
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Semi,
    Colon,
    Dot,
    FatArrow,
    Arrow,
    Question,
    Assign,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

impl Tok {
    fn is_value(&self) -> bool {
        matches!(
            self,
            Tok::Ident(_)
                | Tok::Int(_)
                | Tok::Float(_)
                | Tok::Str(_)
                | Tok::True
                | Tok::False
                | Tok::RParen
                | Tok::RBracket
                | Tok::Question
        )
    }

    pub fn describe(&self) -> String {
        match self {
            Tok::Ident(s) => format!("`{s}`"),
            Tok::Int(n) => format!("`{n}`"),
            Tok::Float(x) => format!("`{x:?}`"),
            Tok::Str(_) => "a string".into(),
            Tok::Eof => "the end of the file".into(),
            other => format!("`{}`", other.text()),
        }
    }

    fn text(&self) -> &'static str {
        match self {
            Tok::Function => "function",
            Tok::Struct => "struct",
            Tok::Enum => "enum",
            Tok::Let => "let",
            Tok::Var => "var",
            Tok::Return => "return",
            Tok::If => "if",
            Tok::Else => "else",
            Tok::While => "while",
            Tok::For => "for",
            Tok::In => "in",
            Tok::Match => "match",
            Tok::Inout => "inout",
            Tok::Sink => "sink",
            Tok::True => "true",
            Tok::False => "false",
            Tok::And => "and",
            Tok::Or => "or",
            Tok::Not => "not",
            Tok::Underscore => "_",
            Tok::LBrace => "{",
            Tok::RBrace => "}",
            Tok::LParen => "(",
            Tok::RParen => ")",
            Tok::LBracket => "[",
            Tok::RBracket => "]",
            Tok::Comma => ",",
            Tok::Semi => ";",
            Tok::Colon => ":",
            Tok::Dot => ".",
            Tok::FatArrow => "=>",
            Tok::Arrow => "->",
            Tok::Question => "?",
            Tok::Assign => "=",
            Tok::EqEq => "==",
            Tok::NotEq => "!=",
            Tok::Lt => "<",
            Tok::Le => "<=",
            Tok::Gt => ">",
            Tok::Ge => ">=",
            Tok::Plus => "+",
            Tok::Minus => "-",
            Tok::Star => "*",
            Tok::Slash => "/",
            Tok::Percent => "%",
            Tok::Ident(_) | Tok::Int(_) | Tok::Float(_) | Tok::Str(_) | Tok::Eof => "",
        }
    }
}

pub const KEYWORDS: [(&str, Tok); 19] = [
    ("function", Tok::Function),
    ("struct", Tok::Struct),
    ("enum", Tok::Enum),
    ("let", Tok::Let),
    ("var", Tok::Var),
    ("return", Tok::Return),
    ("if", Tok::If),
    ("else", Tok::Else),
    ("while", Tok::While),
    ("for", Tok::For),
    ("in", Tok::In),
    ("match", Tok::Match),
    ("inout", Tok::Inout),
    ("sink", Tok::Sink),
    ("true", Tok::True),
    ("false", Tok::False),
    ("and", Tok::And),
    ("or", Tok::Or),
    ("not", Tok::Not),
];

pub const RESERVED_FOR_EFFECTS: [&str; 2] = ["once", "cancellable"];

fn keyword(word: &str) -> Option<Tok> {
    KEYWORDS
        .iter()
        .find(|(text, _)| *text == word)
        .map(|(_, tok)| tok.clone())
}

impl Tok {
    pub fn is_keyword(&self) -> bool {
        KEYWORDS.iter().any(|(_, tok)| tok == self)
    }
}

struct Lexer {
    chars: Vec<char>,
    i: usize,
    line: u32,
    col: u32,
}

impl Lexer {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.i + ahead).copied()
    }

    fn take_while(&mut self, wanted: impl Fn(char) -> bool) -> String {
        let mut taken = String::new();
        while let Some(c) = self.peek(0).filter(|c| wanted(*c)) {
            taken.push(c);
            self.bump();
        }
        taken
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.chars.get(self.i).copied()?;
        self.i += 1;
        if ends_a_line(c, self.chars.get(self.i).copied()) {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }

    fn span_from(&self, line: u32, col: u32) -> Span {
        Span {
            line,
            col,
            end_line: self.line,
            end_col: self.col,
            origin: 0,
            node: 0,
            sentence: None,
        }
    }
}

fn ends_a_line(c: char, next: Option<char>) -> bool {
    c == '\n' || (c == '\r' && next != Some('\n'))
}

pub fn lines(source: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut start = Some(0);
    std::iter::from_fn(move || {
        let from = start?;
        let rest = &source[from..];
        let Some(at) = rest.find(['\r', '\n']) else {
            start = None;
            return Some((from, rest));
        };
        let ending = if rest[at..].starts_with("\r\n") { 2 } else { 1 };
        start = Some(from + at + ending);
        Some((from, &rest[..at]))
    })
}

pub fn lex(src: &str) -> Result<Vec<Token>, Diagnostic> {
    match tokens(src) {
        (tokens, None) => Ok(tokens),
        (_, Some(error)) => Err(error),
    }
}

pub(crate) fn is_layout(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

pub(crate) fn tokens(src: &str) -> (Vec<Token>, Option<Diagnostic>) {
    let mut out: Vec<Token> = Vec::new();
    let mut lx = Lexer {
        chars: src.chars().collect(),
        i: 0,
        line: 1,
        col: 1,
    };
    let error = next_tokens(&mut lx, &mut out).err();
    if let Some(error) = &error {
        out.push(Token {
            tok: Tok::Eof,
            span: error.span,
        });
    }
    (out, error)
}

fn next_tokens(lx: &mut Lexer, out: &mut Vec<Token>) -> Result<(), Diagnostic> {
    let mut open_brackets = 0usize;
    loop {
        while lx.peek(0).is_some_and(is_layout) {
            lx.bump();
        }
        let (line, col) = (lx.line, lx.col);
        if let Some(marker) = comment_marker(lx) {
            lx.bump();
            lx.bump();
            return Err(diag(
                Code::CommentNotAllowed,
                lx.span_from(line, col),
                comment_message(marker),
            ));
        }
        let Some(c) = lx.peek(0) else {
            out.push(Token {
                tok: Tok::Eof,
                span: lx.span_from(line, col),
            });
            return Ok(());
        };
        let prev_is_value = out.last().is_some_and(|t| t.tok.is_value());
        let tok = if c.is_ascii_digit()
            || (c == '-' && !prev_is_value && lx.peek(1).is_some_and(|d| d.is_ascii_digit()))
        {
            number(lx, line, col)?
        } else if c.is_ascii_alphabetic() || c == '_' {
            let word = lx.take_while(|c| c.is_ascii_alphanumeric() || c == '_');
            if lx.peek(0).is_some_and(|c| c.is_alphanumeric()) {
                lx.bump();
                return Err(diag(
                    Code::UnknownCharacter,
                    lx.span_from(line, col),
                    "names use ASCII letters, digits and `_` only",
                ));
            }
            if RESERVED_FOR_EFFECTS.contains(&word.as_str()) {
                return Err(diag(
                    Code::ReservedForEffects,
                    lx.span_from(line, col),
                    format!("`{word}` is reserved for the effects chapter and is not in v0 core"),
                ));
            }
            if word == "_" {
                Tok::Underscore
            } else {
                keyword(&word).unwrap_or(Tok::Ident(word))
            }
        } else if c == '"' {
            string(lx, line, col)?
        } else {
            lx.bump();
            let next = lx.peek(0);
            let two = |lx: &mut Lexer, t: Tok| {
                lx.bump();
                t
            };
            match (c, next) {
                ('=', Some('>')) => two(lx, Tok::FatArrow),
                ('=', Some('=')) => two(lx, Tok::EqEq),
                ('!', Some('=')) => two(lx, Tok::NotEq),
                ('<', Some('=')) => two(lx, Tok::Le),
                ('>', Some('=')) => two(lx, Tok::Ge),
                ('-', Some('>')) => two(lx, Tok::Arrow),
                ('{', _) => Tok::LBrace,
                ('}', _) => Tok::RBrace,
                ('(', _) => Tok::LParen,
                (')', _) => Tok::RParen,
                ('[', _) => Tok::LBracket,
                (']', _) => Tok::RBracket,
                (',', _) => Tok::Comma,
                (';', _) => Tok::Semi,
                (':', _) => Tok::Colon,
                ('.', _) => Tok::Dot,
                ('?', _) => Tok::Question,
                ('=', _) => Tok::Assign,
                ('<', _) => Tok::Lt,
                ('>', _) => Tok::Gt,
                ('+', _) => Tok::Plus,
                ('-', _) => Tok::Minus,
                ('*', _) => Tok::Star,
                ('/', _) => Tok::Slash,
                ('%', _) => Tok::Percent,
                _ => {
                    return Err(diag(
                        Code::UnknownCharacter,
                        lx.span_from(line, col),
                        format!("unknown character `{c}` (U+{:04X})", u32::from(c)),
                    ));
                }
            }
        };
        let span = lx.span_from(line, col);
        if matches!(tok, Tok::LBrace | Tok::LParen | Tok::LBracket) {
            open_brackets += 1;
            if open_brackets > MAX_NESTING {
                return Err(diag(
                    Code::NestedTooDeeply,
                    span,
                    format!(
                        "brackets are nested more than {MAX_NESTING} levels deep; split this into smaller functions or `let` steps"
                    ),
                ));
            }
        } else if matches!(tok, Tok::RBrace | Tok::RParen | Tok::RBracket) {
            open_brackets = open_brackets.saturating_sub(1);
        }
        out.push(Token { tok, span });
    }
}

fn comment_marker(lx: &Lexer) -> Option<&'static str> {
    match (lx.peek(0)?, lx.peek(1)?) {
        ('/', '/') => Some("//"),
        ('/', '*') => Some("/*"),
        ('*', '/') => Some("*/"),
        _ => None,
    }
}

fn comment_message(marker: &str) -> String {
    format!(
        "`{marker}` is comment syntax, and Pappaya has no comments; describe what this file does in its folder's README.md instead"
    )
}

fn number(lx: &mut Lexer, line: u32, col: u32) -> Result<Tok, Diagnostic> {
    let mut text = String::new();
    if lx.peek(0) == Some('-') {
        text.push('-');
        lx.bump();
    }
    text.push_str(&lx.take_while(|c| c.is_ascii_digit()));
    if lx.peek(0) == Some('.') && lx.peek(1).is_some_and(|c| c.is_ascii_digit()) {
        text.push('.');
        lx.bump();
        text.push_str(&lx.take_while(|c| c.is_ascii_digit()));
        return match text.parse::<f64>() {
            Ok(value) if value.is_finite() => Ok(Tok::Float(value)),
            _ => Err(diag(
                Code::NumberOutOfRange,
                lx.span_from(line, col),
                format!("`{text}` is outside the Float range"),
            )),
        };
    }
    text.parse::<i64>().map(Tok::Int).map_err(|_| {
        diag(
            Code::NumberOutOfRange,
            lx.span_from(line, col),
            format!(
                "`{text}` is outside the Int range {} to {}",
                i64::MIN,
                i64::MAX
            ),
        )
    })
}

fn at_line_end(lx: &Lexer) -> bool {
    matches!(lx.peek(0), None | Some('\n' | '\r'))
}

fn unclosed_string(lx: &Lexer, line: u32, col: u32) -> Diagnostic {
    diag(
        Code::UnterminatedString,
        lx.span_from(line, col),
        "this string does not close on its line",
    )
}

fn string(lx: &mut Lexer, line: u32, col: u32) -> Result<Tok, Diagnostic> {
    lx.bump();
    let mut s = String::new();
    loop {
        let Some(next) = lx.peek(0).filter(|_| !at_line_end(lx)) else {
            return Err(unclosed_string(lx, line, col));
        };
        match next {
            '"' => {
                lx.bump();
                return Ok(Tok::Str(s));
            }
            '\\' => {
                let (el, ec) = (lx.line, lx.col);
                lx.bump();
                if at_line_end(lx) {
                    return Err(unclosed_string(lx, line, col));
                }
                let escaped = lx.bump();
                s.push(match escaped {
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some('"') => '"',
                    Some('\\') => '\\',
                    _ => {
                        return Err(diag(
                            Code::UnknownCharacter,
                            lx.span_from(el, ec),
                            "unknown escape; use \\n, \\t, \\\" or \\\\",
                        ));
                    }
                });
            }
            c => {
                lx.bump();
                s.push(c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(src: &str) -> Vec<Tok> {
        lex(src).unwrap().into_iter().map(|t| t.tok).collect()
    }

    fn err(src: &str) -> Code {
        lex(src).unwrap_err().code
    }

    #[test]
    fn lexes_keywords_and_idents() {
        assert_eq!(
            toks("function main() -> Int { let x_1 = 2; }"),
            vec![
                Tok::Function,
                Tok::Ident("main".into()),
                Tok::LParen,
                Tok::RParen,
                Tok::Arrow,
                Tok::Ident("Int".into()),
                Tok::LBrace,
                Tok::Let,
                Tok::Ident("x_1".into()),
                Tok::Assign,
                Tok::Int(2),
                Tok::Semi,
                Tok::RBrace,
                Tok::Eof
            ]
        );
        assert_eq!(
            toks("_ => == != <= >="),
            vec![
                Tok::Underscore,
                Tok::FatArrow,
                Tok::EqEq,
                Tok::NotEq,
                Tok::Le,
                Tok::Ge,
                Tok::Eof
            ]
        );
        assert_eq!(
            toks("1.5 a.b"),
            vec![
                Tok::Float(1.5),
                Tok::Ident("a".into()),
                Tok::Dot,
                Tok::Ident("b".into()),
                Tok::Eof
            ]
        );
    }

    #[test]
    fn string_escapes() {
        assert_eq!(
            toks(r#""a\n\"b\"\t\\""#),
            vec![Tok::Str("a\n\"b\"\t\\".into()), Tok::Eof]
        );
    }

    #[test]
    fn unterminated_string_is_p0002() {
        assert_eq!(err("\"abc"), Code::UnterminatedString);
        assert_eq!(err("\"ab\ncd\""), Code::UnterminatedString);
    }

    #[test]
    fn unknown_char_is_p0003() {
        assert_eq!(err("let a = 1 @ 2;"), Code::UnknownCharacter);
        assert_eq!(err("let é = 1;"), Code::UnknownCharacter);
    }

    #[test]
    fn max_int_ok() {
        assert_eq!(
            toks("9223372036854775807"),
            vec![Tok::Int(i64::MAX), Tok::Eof]
        );
    }

    #[test]
    fn min_int_ok() {
        assert_eq!(
            toks("-9223372036854775808"),
            vec![Tok::Int(i64::MIN), Tok::Eof]
        );
        assert_eq!(
            toks("f(-1)"),
            vec![
                Tok::Ident("f".into()),
                Tok::LParen,
                Tok::Int(-1),
                Tok::RParen,
                Tok::Eof
            ]
        );
        assert_eq!(
            toks("x-1"),
            vec![Tok::Ident("x".into()), Tok::Minus, Tok::Int(1), Tok::Eof]
        );
        assert_eq!(
            toks("a[0]-1"),
            vec![
                Tok::Ident("a".into()),
                Tok::LBracket,
                Tok::Int(0),
                Tok::RBracket,
                Tok::Minus,
                Tok::Int(1),
                Tok::Eof
            ]
        );
        assert_eq!(toks("- 1"), vec![Tok::Minus, Tok::Int(1), Tok::Eof]);
    }

    #[test]
    fn too_big_is_p0006() {
        assert_eq!(err("9223372036854775808"), Code::NumberOutOfRange);
        assert_eq!(err("-9223372036854775809"), Code::NumberOutOfRange);
    }

    #[test]
    fn once_is_p0007() {
        assert_eq!(err("once function f() {}"), Code::ReservedForEffects);
        assert_eq!(err("cancellable line {}"), Code::ReservedForEffects);
    }

    #[test]
    fn spans_count_characters() {
        let ts = lex("\"é\" x\n  y").unwrap();
        assert_eq!(
            ts[0].span,
            Span {
                line: 1,
                col: 1,
                end_line: 1,
                end_col: 4,
                origin: 0,
                node: 0,
                sentence: None
            }
        );
        assert_eq!(
            ts[1].span,
            Span {
                line: 1,
                col: 5,
                end_line: 1,
                end_col: 6,
                origin: 0,
                node: 0,
                sentence: None
            }
        );
        assert_eq!(
            ts[2].span,
            Span {
                line: 2,
                col: 3,
                end_line: 2,
                end_col: 4,
                origin: 0,
                node: 0,
                sentence: None
            }
        );
    }

    #[test]
    fn whitespace_is_space_tab_and_line_ends_only() {
        assert_eq!(
            toks("a \t\r\nb"),
            [Tok::Ident("a".into()), Tok::Ident("b".into()), Tok::Eof]
        );
        for odd in ["a\u{a0}b", "a\u{3000}b", "a\u{b}b", "a\u{c}b", "\u{feff}a"] {
            assert_eq!(err(odd), Code::UnknownCharacter, "{odd:?}");
        }
    }

    #[test]
    fn backslash_at_the_end_of_a_line_leaves_the_string_open() {
        assert_eq!(err("\"a\\"), Code::UnterminatedString);
        assert_eq!(err("\"a\\\nb\""), Code::UnterminatedString);
    }

    #[test]
    fn float_literal_outside_the_float_range_is_p0006() {
        let huge = format!("1{}.0", "0".repeat(400));
        assert_eq!(err(&huge), Code::NumberOutOfRange);
    }

    #[test]
    fn minus_after_try_operator_subtracts() {
        assert_eq!(toks("r?-1")[2..4], [Tok::Minus, Tok::Int(1)]);
    }

    #[test]
    fn comment_syntax_is_p0009_wherever_it_stands() {
        let line_comment = "`//` is comment syntax, and Pappaya has no comments; describe what this file does in its folder's README.md instead";
        let block_start = "`/*` is comment syntax, and Pappaya has no comments; describe what this file does in its folder's README.md instead";
        let block_end = "`*/` is comment syntax, and Pappaya has no comments; describe what this file does in its folder's README.md instead";
        for (src, line, col, message) in [
            ("// note\nfunction main() {}", 1, 1, line_comment),
            ("let K = 1; // note", 1, 12, line_comment),
            ("a //", 1, 3, line_comment),
            ("a\n  //", 2, 3, line_comment),
            ("\"x\"//y", 1, 4, line_comment),
            ("/* note */", 1, 1, block_start),
            ("a */ b", 1, 3, block_end),
            ("a*/b", 1, 2, block_end),
        ] {
            let error = lex(src).unwrap_err();
            assert_eq!(error.code, Code::CommentNotAllowed, "{src:?}");
            assert_eq!(
                error.span,
                Span {
                    line,
                    col,
                    end_line: line,
                    end_col: col + 2,
                    origin: 0,
                    node: 0,
                    sentence: None
                },
                "{src:?}"
            );
            assert_eq!(error.message, message, "{src:?}");
        }
    }

    #[test]
    fn slashes_apart_or_beside_other_operators_are_division() {
        assert_eq!(
            toks("a / /b"),
            [
                Tok::Ident("a".into()),
                Tok::Slash,
                Tok::Slash,
                Tok::Ident("b".into()),
                Tok::Eof
            ]
        );
        assert_eq!(
            toks("a * /b"),
            [
                Tok::Ident("a".into()),
                Tok::Star,
                Tok::Slash,
                Tok::Ident("b".into()),
                Tok::Eof
            ]
        );
        assert_eq!(
            toks("a * b / c"),
            [
                Tok::Ident("a".into()),
                Tok::Star,
                Tok::Ident("b".into()),
                Tok::Slash,
                Tok::Ident("c".into()),
                Tok::Eof
            ]
        );
    }

    #[test]
    fn slashes_that_only_look_like_ascii_are_unknown_characters() {
        for lookalike in [
            "\u{2215}\u{2215} note",
            "\u{ff0f}\u{ff0f} note",
            "\u{2044}\u{2044}",
        ] {
            assert_eq!(err(lookalike), Code::UnknownCharacter, "{lookalike:?}");
        }
    }

    #[test]
    fn a_name_before_a_string_is_not_a_raw_string() {
        assert_eq!(
            toks("r\"//x\""),
            [Tok::Ident("r".into()), Tok::Str("//x".into()), Tok::Eof]
        );
    }

    #[test]
    fn comment_markers_inside_a_string_are_text() {
        assert_eq!(
            toks("\"https://x /* y */\" a / b"),
            [
                Tok::Str("https://x /* y */".into()),
                Tok::Ident("a".into()),
                Tok::Slash,
                Tok::Ident("b".into()),
                Tok::Eof
            ]
        );
    }
}
