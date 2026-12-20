use std::ffi::OsStr;
use std::io::IsTerminal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colour {
    Plain,
    Ansi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Error,
    Strong,
    Gutter,
    Mark,
    Fix,
    Removed,
    Added,
    Hunk,
}

impl Style {
    fn sgr(self) -> &'static str {
        match self {
            Style::Error | Style::Mark => "1;31",
            Style::Strong => "1",
            Style::Gutter => "1;34",
            Style::Fix => "1;36",
            Style::Removed => "31",
            Style::Added => "32",
            Style::Hunk => "36",
        }
    }
}

pub struct Environment<'a> {
    pub no_color: Option<&'a OsStr>,
    pub clicolor_force: Option<&'a OsStr>,
    pub clicolor: Option<&'a OsStr>,
    pub term: Option<&'a OsStr>,
    pub terminal: bool,
}

fn is_set(value: Option<&OsStr>) -> bool {
    value.is_some_and(|value| !value.is_empty())
}

fn forced(clicolor_force: Option<&OsStr>) -> bool {
    is_set(clicolor_force) && clicolor_force != Some(OsStr::new("0"))
}

fn shows_colour(environment: &Environment<'_>) -> bool {
    environment.terminal
        && environment.term != Some(OsStr::new("dumb"))
        && environment.clicolor != Some(OsStr::new("0"))
}

impl Colour {
    pub fn chosen(environment: &Environment<'_>) -> Colour {
        let wanted = forced(environment.clicolor_force) || shows_colour(environment);
        if wanted && !is_set(environment.no_color) {
            Colour::Ansi
        } else {
            Colour::Plain
        }
    }

    fn for_stream(terminal: bool) -> Colour {
        let no_color = std::env::var_os("NO_COLOR");
        let clicolor_force = std::env::var_os("CLICOLOR_FORCE");
        let clicolor = std::env::var_os("CLICOLOR");
        let term = std::env::var_os("TERM");
        Colour::chosen(&Environment {
            no_color: no_color.as_deref(),
            clicolor_force: clicolor_force.as_deref(),
            clicolor: clicolor.as_deref(),
            term: term.as_deref(),
            terminal,
        })
    }

    pub fn for_stdout() -> Colour {
        Colour::for_stream(std::io::stdout().is_terminal())
    }

    pub fn for_stderr() -> Colour {
        Colour::for_stream(std::io::stderr().is_terminal())
    }

    pub fn paint(self, style: Style, text: &str) -> String {
        match self {
            Colour::Plain => text.to_owned(),
            Colour::Ansi if text.is_empty() => String::new(),
            Colour::Ansi => format!("\x1b[{}m{text}\x1b[0m", style.sgr()),
        }
    }
}
