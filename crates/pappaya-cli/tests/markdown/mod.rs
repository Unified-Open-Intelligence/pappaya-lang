use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::ops::Range;

#[derive(Debug, PartialEq)]
pub struct Block {
    pub lang: String,
    pub text: String,
}

pub fn block(lang: &str, text: String) -> Block {
    Block {
        lang: lang.to_owned(),
        text,
    }
}

pub struct CodeBlock {
    pub section: String,
    pub block: Block,
    pub closed: bool,
}

pub struct Document {
    pub blocks: Vec<CodeBlock>,
    pub code: Vec<String>,
    pub html: Vec<Range<usize>>,
    pub links: Vec<String>,
    pub headings: Vec<String>,
    pub text: Vec<(Range<usize>, String)>,
    pub definitions: Vec<String>,
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH
}

fn fence_closed(source: &str, text: &str) -> bool {
    source.lines().count() == text.lines().count() + 2
}

struct Walk<'a> {
    source: &'a str,
    document: Document,
    section: String,
    heading: Option<String>,
    code_block: Option<(CodeBlock, Option<Range<usize>>)>,
}

impl Walk<'_> {
    fn start(&mut self, tag: Tag, range: Range<usize>) {
        match tag {
            Tag::Heading { .. } => self.heading = Some(String::new()),
            Tag::CodeBlock(kind) => {
                let (lang, fence) = match kind {
                    CodeBlockKind::Fenced(info) => (info.trim().to_owned(), Some(range)),
                    CodeBlockKind::Indented => ("indented".to_owned(), None),
                };
                let code = CodeBlock {
                    section: self.section.clone(),
                    block: block(&lang, String::new()),
                    closed: true,
                };
                self.code_block = Some((code, fence));
            }
            Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                self.document.links.push(dest_url.to_string())
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Heading(level) => {
                let title = self.heading.take().unwrap_or_default();
                if level == HeadingLevel::H2 {
                    self.section = title.clone();
                }
                self.document.headings.push(title);
            }
            TagEnd::CodeBlock => {
                if let Some((mut code, fence)) = self.code_block.take() {
                    code.closed = fence
                        .is_none_or(|range| fence_closed(&self.source[range], &code.block.text));
                    self.document.blocks.push(code);
                }
            }
            _ => {}
        }
    }

    fn text(&mut self, text: &str, range: Range<usize>) {
        if let Some((open, _)) = self.code_block.as_mut() {
            open.block.text.push_str(text);
            return;
        }
        if let Some(heading) = self.heading.as_mut() {
            heading.push_str(text);
        }
        self.document.text.push((range, text.to_owned()));
    }

    fn event(&mut self, event: Event, range: Range<usize>) {
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(&text, range),
            Event::Code(code) => {
                if let Some(heading) = self.heading.as_mut() {
                    heading.push_str(&code);
                }
                self.document.code.push(code.to_string());
            }
            Event::Html(_) | Event::InlineHtml(_) => self.document.html.push(range),
            Event::SoftBreak | Event::HardBreak => self.text(" ", range),
            _ => {}
        }
    }
}

pub fn parse(markdown: &str) -> Document {
    let mut walk = Walk {
        source: markdown,
        document: Document {
            blocks: Vec::new(),
            code: Vec::new(),
            html: Vec::new(),
            links: Vec::new(),
            headings: Vec::new(),
            text: Vec::new(),
            definitions: Vec::new(),
        },
        section: String::new(),
        heading: None,
        code_block: None,
    };
    let mut events = Parser::new_ext(markdown, options()).into_offset_iter();
    for (event, range) in events.by_ref() {
        walk.event(event, range);
    }
    walk.document.definitions = events
        .reference_definitions()
        .iter()
        .map(|(label, _)| label.to_owned())
        .collect();
    walk.document
}
