pub const WIDTH: usize = 100;
pub const INDENT: usize = 4;

pub(crate) enum Doc {
    Text(String),
    Line,
    SoftLine,
    HardLine,
    BlankLine,
    Concat(Vec<Doc>),
    Nest(Box<Doc>),
    Group(Box<Doc>),
    IfBroken(&'static str),
}

pub(crate) fn text(text: impl Into<String>) -> Doc {
    Doc::Text(text.into())
}

pub(crate) fn concat(parts: impl IntoIterator<Item = Doc>) -> Doc {
    Doc::Concat(parts.into_iter().collect())
}

pub(crate) fn nest(inner: Doc) -> Doc {
    Doc::Nest(Box::new(inner))
}

pub(crate) fn group(inner: Doc) -> Doc {
    Doc::Group(Box::new(inner))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Flat,
    Broken,
}

struct Command<'a> {
    indent: usize,
    mode: Mode,
    doc: &'a Doc,
}

struct Printer {
    out: String,
    column: usize,
    pending_indent: usize,
}

impl Printer {
    fn write(&mut self, text: &str) {
        if self.pending_indent > 0 {
            self.out.push_str(&" ".repeat(self.pending_indent));
            self.pending_indent = 0;
        }
        self.out.push_str(text);
        self.column += text.chars().count();
    }

    fn newline(&mut self, indent: usize, blank: bool) {
        self.out.push('\n');
        if blank {
            self.out.push('\n');
        }
        self.column = indent;
        self.pending_indent = indent;
    }
}

pub(crate) fn print(doc: &Doc) -> String {
    let mut printer = Printer {
        out: String::new(),
        column: 0,
        pending_indent: 0,
    };
    let mut stack = vec![Command {
        indent: 0,
        mode: Mode::Broken,
        doc,
    }];
    while let Some(Command { indent, mode, doc }) = stack.pop() {
        match doc {
            Doc::Text(text) => printer.write(text),
            Doc::Line if mode == Mode::Flat => printer.write(" "),
            Doc::SoftLine if mode == Mode::Flat => {}
            Doc::Line | Doc::SoftLine | Doc::HardLine => printer.newline(indent, false),
            Doc::BlankLine => printer.newline(indent, true),
            Doc::Concat(parts) => {
                stack.extend(parts.iter().rev().map(|doc| Command { indent, mode, doc }))
            }
            Doc::Nest(inner) => stack.push(Command {
                indent: indent + INDENT,
                mode,
                doc: inner,
            }),
            Doc::Group(inner) => {
                let room = WIDTH.saturating_sub(printer.column);
                let mode = if mode == Mode::Flat || fits(room, inner, &stack) {
                    Mode::Flat
                } else {
                    Mode::Broken
                };
                stack.push(Command {
                    indent,
                    mode,
                    doc: inner,
                });
            }
            Doc::IfBroken(text) if mode == Mode::Broken => printer.write(text),
            Doc::IfBroken(_) => {}
        }
    }
    printer.out
}

fn fits(room: usize, group: &Doc, rest: &[Command<'_>]) -> bool {
    let mut room = room as isize;
    let mut pending = vec![(Mode::Flat, group)];
    let mut rest = rest.iter().rev();
    while room >= 0 {
        let Some((mode, doc)) = pending
            .pop()
            .or_else(|| rest.next().map(|command| (command.mode, command.doc)))
        else {
            return true;
        };
        match doc {
            Doc::Text(text) => room -= text.chars().count() as isize,
            Doc::Line if mode == Mode::Flat => room -= 1,
            Doc::SoftLine if mode == Mode::Flat => {}
            Doc::Line | Doc::SoftLine | Doc::HardLine | Doc::BlankLine => return true,
            Doc::Concat(parts) => pending.extend(parts.iter().rev().map(|doc| (mode, doc))),
            Doc::Nest(inner) | Doc::Group(inner) => pending.push((mode, inner)),
            Doc::IfBroken(text) if mode == Mode::Broken => room -= text.chars().count() as isize,
            Doc::IfBroken(_) => {}
        }
    }
    false
}
