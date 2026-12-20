use std::fmt::Write as _;
use std::io::{self, Write};
use std::sync::OnceLock;

use crate::abort::{Code, Reason, Site, Source};
use crate::context::{EXIT_ABORT, EXIT_ERR};

const EXIT_UNREPORTED: u8 = 74;

static CHOSEN: OnceLock<bool> = OnceLock::new();

pub(crate) fn enabled() -> bool {
    CHOSEN.get().copied().unwrap_or(false)
}

pub(crate) fn select() -> bool {
    *CHOSEN.get_or_init(|| std::env::var_os("PAPPAYA_DIAGNOSTICS").is_some_and(|v| v == "json"))
}

fn quoted(text: &str) -> String {
    let mut result = String::with_capacity(text.len() + 2);
    result.push('"');
    for c in text.chars() {
        match c {
            '"' => result.push_str(r#"\""#),
            '\\' => result.push_str(r"\\"),
            '\n' => result.push_str(r"\n"),
            '\r' => result.push_str(r"\r"),
            '\t' => result.push_str(r"\t"),
            '\u{08}' => result.push_str(r"\b"),
            '\u{0c}' => result.push_str(r"\f"),
            ' '..='~' => result.push(c),
            _ => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    write!(result, "\\u{unit:04x}").expect("writing into a String");
                }
            }
        }
    }
    result.push('"');
    result
}

fn nullable(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_owned(), quoted)
}

fn range(site: Site) -> String {
    format!(
        r#"{{"start":{{"line":{},"column":{}}},"end":{{"line":{},"column":{}}}}}"#,
        site.line, site.col, site.end_line, site.end_col
    )
}

#[derive(Default)]
struct Diagnostic {
    stage: &'static str,
    message: String,
    code: Option<Code>,
    file: Option<&'static str>,
    at: Option<Site>,
    chapter: Option<&'static str>,
    sentence: Option<usize>,
}

impl Diagnostic {
    fn abort(source: Source, at: Site, reason: Reason) -> Self {
        let mut diagnostic = Self {
            stage: "run",
            code: Some(reason.code()),
            file: Some(source.path),
            ..Self::default()
        };
        if source.sentences.is_some() {
            diagnostic.message = reason.in_english();
            if let Some(sentence) = source.sentence(at) {
                diagnostic.file = Some(sentence.file);
                diagnostic.chapter = sentence.chapter;
                diagnostic.sentence = Some(sentence.number);
                diagnostic.at = Some(sentence.range);
            }
        } else {
            diagnostic.message = reason.in_strict_code();
            diagnostic.at = Some(at);
        }
        diagnostic
    }

    fn line(&self) -> String {
        let rule = self.code.map(|code| format!("core:{}", code.rule));
        format!(
            concat!(
                r#"{{"version":1,"stage":"{}","severity":"error","message":{},"code":{},"rule":{},"#,
                r#""file":{},"range":{},"chapter":{},"sentence":{},"fix":null}}"#,
                "\n"
            ),
            self.stage,
            quoted(&self.message),
            nullable(self.code.map(|c| c.id)),
            nullable(rule.as_deref()),
            nullable(self.file),
            self.at.map_or_else(|| "null".to_owned(), range),
            nullable(self.chapter),
            self.sentence
                .map_or_else(|| "null".to_owned(), |n| n.to_string()),
        )
    }
}

pub(crate) fn output(out: &mut dyn Write, text: &str) -> io::Result<()> {
    let line = format!("{{\"version\":1,\"output\":{}}}\n", quoted(text));
    out.write_all(line.as_bytes())?;
    out.flush()
}

fn finish(out: &mut dyn Write, status: u8, diagnostic: Option<Diagnostic>) -> u8 {
    let count = usize::from(diagnostic.is_some());
    if let Some(record) = diagnostic
        && out.write_all(record.line().as_bytes()).is_err()
    {
        return EXIT_UNREPORTED;
    }
    let end = format!("{{\"version\":1,\"end\":true,\"count\":{count},\"stopped\":false}}\n");
    match out.write_all(end.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => status,
        Err(_) => EXIT_UNREPORTED,
    }
}

pub(crate) fn completed(out: &mut dyn Write, status: u8) -> u8 {
    finish(out, status, None)
}

pub(crate) fn aborted(out: &mut dyn Write, source: Source, at: Site, reason: Reason) -> u8 {
    finish(out, EXIT_ABORT, Some(Diagnostic::abort(source, at, reason)))
}

pub(crate) fn refused(out: &mut dyn Write, message: String) -> u8 {
    finish(
        out,
        EXIT_ABORT,
        Some(Diagnostic {
            stage: "host",
            message,
            ..Diagnostic::default()
        }),
    )
}

pub(crate) fn panicked(out: &mut dyn Write) -> u8 {
    finish(
        out,
        EXIT_ERR,
        Some(Diagnostic {
            stage: "internal",
            message: "internal error, please report it".to_owned(),
            ..Diagnostic::default()
        }),
    )
}
