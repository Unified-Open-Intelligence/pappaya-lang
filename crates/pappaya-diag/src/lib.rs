pub mod rules;

use std::fmt;
use std::num::NonZeroU32;

use serde::{Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Span {
    pub line: u32,
    pub col: u32,
    pub end_line: u32,
    pub end_col: u32,
    #[serde(skip)]
    pub origin: u32,
    #[serde(skip)]
    pub node: u32,
    #[serde(skip)]
    pub sentence: Option<NonZeroU32>,
}

impl Span {
    pub fn file_start() -> Span {
        Span {
            line: 1,
            col: 1,
            end_line: 1,
            end_col: 1,
            origin: 0,
            node: 0,
            sentence: None,
        }
    }

    pub fn reading_order(self) -> (u32, u32, u32) {
        (
            self.sentence.map_or(0, NonZeroU32::get),
            self.line,
            self.col,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Edit {
    pub span: Span,
    pub replacement: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fix {
    pub message: String,
    pub edits: Vec<Edit>,
}

macro_rules! codes {
    ($($name:ident = $id:literal, $rule:literal, $title:literal;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Code {
            $($name),+
        }

        impl Code {
            pub const ALL: &[Code] = &[$(Code::$name),+];

            pub fn id(self) -> &'static str {
                match self {
                    $(Code::$name => $id),+
                }
            }

            pub fn rule(self) -> &'static str {
                match self {
                    $(Code::$name => $rule),+
                }
            }

            pub fn title(self) -> &'static str {
                match self {
                    $(Code::$name => $title),+
                }
            }
        }
    };
}

codes! {
    UnexpectedToken = "P0001", "S2", "unexpected token";
    UnterminatedString = "P0002", "S1", "unterminated string";
    UnknownCharacter = "P0003", "S1", "unknown character";
    ReservedWord = "P0004", "S1", "reserved word used as a name";
    NumberOutOfRange = "P0006", "S1", "number out of range";
    ReservedForEffects = "P0007", "S1", "reserved for the effects chapter";
    NestedTooDeeply = "P0008", "S3", "nested too deeply";
    CommentNotAllowed = "P0009", "S1", "Pappaya has no comments";
    TypeMismatch = "E0100", "R1", "type mismatch";
    UnknownName = "E0101", "R3", "unknown name";
    UnknownFunction = "E0102", "R3", "unknown function";
    WrongArgumentCount = "E0103", "R1", "wrong number of arguments";
    UnknownField = "E0104", "R1", "unknown field";
    UncoveredCase = "E0105", "R7", "match does not cover every case";
    UnknownType = "E0106", "R1", "unknown type";
    UnknownOption = "E0108", "R7", "unknown option";
    WrongOptionValueCount = "E0109", "R7", "wrong number of option values";
    RecordFieldMismatch = "E0110", "R1", "record literal fields do not match the record";
    ConditionNotBool = "E0111", "R8", "condition is not Bool";
    CannotInfer = "E0112", "R3", "cannot infer type; add a type";
    DuplicateDefinition = "E0113", "R11", "duplicate definition";
    ForNeedsList = "E0115", "R8", "for loop needs a List";
    BadIndex = "E0116", "R1", "bad index";
    PatternMismatch = "E0118", "R7", "pattern does not fit the value";
    MissingReturn = "E0119", "R9", "function may end without returning a value";
    BadMain = "E0121", "R17", "main is missing or takes parameters the host cannot give";
    HandleMisused = "E0122", "R18", "handle used outside a parameter, or an argument that is not a name";
    HandleMode = "E0123", "R18", "mode word on a handle, or on main's `List[String]` argument";
    InputAskedTwice = "E0124", "R18", "main asks for the same input twice";
    ImmutableAssignment = "E0200", "R4", "assignment to an immutable value";
    ExclusivityViolation = "E0201", "R6", "exclusivity violation";
    MissingModeMarker = "E0202", "R5", "missing argument mode marker";
    UseAfterSink = "E0203", "R5", "use after sink";
    MisplacedTry = "E0204", "R10", "try used outside a matching Result function";
    InoutNotMutablePlace = "E0206", "R5", "inout argument is not a mutable place";
    ModeMarkerMismatch = "E0207", "R5", "argument mode marker does not match the parameter";
    GlobalMutableState = "E0401", "R11", "global mutable state is not allowed";
    IntegerOverflow = "R0001", "R1", "integer overflow";
    IndexOutOfRange = "R0002", "R15", "index out of range";
    DivisionByZero = "R0003", "R15", "division by zero";
    CallTooDeep = "R0004", "R17", "call depth over 10,000";
    OutputFailed = "R0005", "R18", "output could not be written";
}

impl Code {
    pub fn from_id(id: &str) -> Option<Code> {
        Code::ALL.iter().copied().find(|code| code.id() == id)
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

impl Serialize for Code {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.id())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub code: Code,
    pub message: String,
    pub span: Span,
    pub fix: Option<Fix>,
}

impl Diagnostic {
    pub fn rule(&self) -> &'static str {
        self.code.rule()
    }
}

pub fn diag(code: Code, span: Span, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        code,
        message: message.into(),
        span,
        fix: None,
    }
}

#[derive(Serialize)]
struct Reported<'d> {
    code: Code,
    rule: &'static str,
    message: &'d str,
    span: Span,
    #[serde(skip_serializing_if = "Option::is_none")]
    fix: Option<&'d Fix>,
}

impl<'d> From<&'d Diagnostic> for Reported<'d> {
    fn from(diagnostic: &'d Diagnostic) -> Self {
        Reported {
            code: diagnostic.code,
            rule: diagnostic.rule(),
            message: &diagnostic.message,
            span: diagnostic.span,
            fix: diagnostic.fix.as_ref(),
        }
    }
}

impl Serialize for Diagnostic {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Reported::from(self).serialize(serializer)
    }
}

pub fn to_json(diags: &[Diagnostic]) -> String {
    escaped_where_unseen(&serde_json::json!({ "diagnostics": diags }).to_string())
}

pub fn escaped_where_unseen(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        if unseen_in_json(c) {
            let mut units = [0; 2];
            for unit in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn unseen_in_json(c: char) -> bool {
    matches!(c, '\u{7f}'..='\u{9f}' | '\u{2028}' | '\u{2029}')
        || format_character(c)
        || default_ignorable(c)
}

pub fn shown_as_it_is(c: char) -> bool {
    let breaks_lines = matches!(c, '\u{2028}' | '\u{2029}');
    c == '\t' || !(c.is_control() || breaks_lines || unseen(c))
}

pub fn unseen(c: char) -> bool {
    let emoji_needs = matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe0e}' | '\u{fe0f}');
    (format_character(c) || default_ignorable(c)) && !emoji_needs
}

pub fn default_ignorable(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fff8}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

pub fn format_character(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{600}'..='\u{605}'
            | '\u{61c}'
            | '\u{6dd}'
            | '\u{70f}'
            | '\u{890}'..='\u{891}'
            | '\u{8e2}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{110bd}'
            | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0001}'
            | '\u{e0020}'..='\u{e007f}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_egyptian_format_controls_end_at_u_1343f_and_u_13440_is_a_mark_shown_as_it_is() {
        assert!(format_character('\u{13430}'));
        assert!(format_character('\u{1343f}'));
        assert!(!format_character('\u{13440}'));
        assert!(!default_ignorable('\u{13440}'));
        assert!(!unseen('\u{13440}'));
    }

    #[test]
    fn json_escapes_controls_beyond_ascii_separators_and_format_characters_only() {
        let mut found = diag(Code::UnknownName, Span::file_start(), "");
        found.message =
            "a\u{7f}\u{85}\u{9f}\u{2028}\u{2029}\u{200d}\u{e0041}\u{a0}\u{e9}\u{1f980}".into();
        let json = to_json(&[found.clone()]);
        let expected =
            "\"a\\u007f\\u0085\\u009f\\u2028\\u2029\\u200d\\udb40\\udc41\u{a0}\u{e9}\u{1f980}\"";
        assert!(json.contains(expected), "{json}");
        let decoded: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded["diagnostics"][0]["message"], found.message.as_str());
    }

    #[test]
    fn every_code_is_a_letter_and_four_digits_with_a_rule() {
        for code in Code::ALL {
            let (kind, digits) = code.id().split_at(1);
            assert!(matches!(kind, "P" | "E" | "R"), "{code}");
            assert!(
                digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit()),
                "{code}"
            );
            assert!(
                code.rule().starts_with(['S', 'R']),
                "{code} names rule {}",
                code.rule()
            );
            assert!(!code.title().is_empty(), "{code}");
        }
    }

    #[test]
    fn codes_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for code in Code::ALL {
            assert!(seen.insert(code.id()), "{code} twice");
        }
    }

    #[test]
    fn a_code_is_found_by_its_id() {
        for code in Code::ALL {
            assert_eq!(Code::from_id(code.id()), Some(*code));
        }
        assert_eq!(Code::from_id("E0200"), Some(Code::ImmutableAssignment));
        assert_eq!(Code::from_id("E9999"), None);
        assert_eq!(Code::from_id(""), None);
    }

    #[test]
    fn a_code_prints_as_its_id() {
        assert_eq!(Code::TypeMismatch.to_string(), "E0100");
        assert_eq!(Code::CallTooDeep.rule(), "R17");
    }

    #[test]
    fn diag_fills_the_rule() {
        let d = diag(Code::ImmutableAssignment, Span::default(), "x");
        assert_eq!(d.rule(), "R4");
    }

    #[test]
    fn json_shape() {
        let s = Span {
            line: 3,
            col: 5,
            end_line: 3,
            end_col: 8,
            origin: 0,
            node: 0,
            sentence: None,
        };
        let mut d = diag(Code::ImmutableAssignment, s, "cannot assign to `x`");
        d.fix = Some(Fix {
            message: "make it var".into(),
            edits: vec![Edit {
                span: s,
                replacement: "var".into(),
            }],
        });
        let plain = diag(Code::UnknownName, s, "unknown name");
        let got: serde_json::Value = serde_json::from_str(&to_json(&[d, plain])).unwrap();
        let want = serde_json::json!({"diagnostics": [
            {"code": "E0200", "rule": "R4", "message": "cannot assign to `x`",
             "span": {"line": 3, "col": 5, "end_line": 3, "end_col": 8},
             "fix": {"message": "make it var", "edits": [
                 {"span": {"line": 3, "col": 5, "end_line": 3, "end_col": 8}, "replacement": "var"}]}},
            {"code": "E0101", "rule": "R3", "message": "unknown name",
             "span": {"line": 3, "col": 5, "end_line": 3, "end_col": 8}}]});
        assert_eq!(got, want);
    }

    #[test]
    fn a_diagnostic_serialises_as_reported() {
        let s = Span {
            line: 2,
            col: 1,
            end_line: 2,
            end_col: 4,
            origin: 0,
            node: 0,
            sentence: None,
        };
        let got: serde_json::Value = serde_json::from_str(
            &serde_json::to_string(&diag(Code::UnknownName, s, "unknown name")).unwrap(),
        )
        .unwrap();
        let want = serde_json::json!({"code": "E0101", "rule": "R3", "message": "unknown name",
            "span": {"line": 2, "col": 1, "end_line": 2, "end_col": 4}});
        assert_eq!(got, want);
    }
}
