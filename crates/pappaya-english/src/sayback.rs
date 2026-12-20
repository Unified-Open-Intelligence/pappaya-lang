mod analysis;
mod builtins;
mod defs;
mod infer;
mod names;
mod runs;
mod sentences;
mod speaker;
mod statements;
mod tree;
mod ty;
mod values;
mod words;

use std::collections::HashMap;

use pappaya_syntax::ast::Program;

use analysis::Analysis;
use speaker::Speaker;

use crate::map::span_sentence;
use crate::text::Text;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaidFile {
    pub name: String,
    pub lines: Vec<String>,
}

pub fn say_back(program: &Program) -> Vec<String> {
    let numbered = crate::numbered(program);
    let divisions = crate::divisions::typed(&numbered);
    let analysis = Analysis::new(&numbered).typing_divisions(divisions);
    Speaker::new(&analysis).program()
}

pub(crate) fn said_in_its_files(
    program: &Program,
    text: &Text,
    divisions: HashMap<u32, bool>,
) -> Vec<SaidFile> {
    let mut chapter_of = vec![0; text.sentences.len()];
    for (index, chapter) in text.chapters.iter().enumerate() {
        for sentence in &chapter.sentences {
            chapter_of[*sentence] = index;
        }
    }
    let numbered = crate::numbered(program);
    let analysis = Analysis::new(&numbered).typing_divisions(divisions);
    let mut placed: Vec<(usize, Vec<String>)> = Speaker::in_chapters(&analysis, &chapter_of)
        .placed()
        .into_iter()
        .map(|(span, said)| {
            let sentence = span_sentence(span).expect(
                "every construct the say-back says of a checked English program names its sentence",
            );
            (sentence, said)
        })
        .collect();
    placed.sort_by_key(|(sentence, _)| *sentence);
    let mut chapters: Vec<Vec<String>> = vec![Vec::new(); text.chapters.len()];
    for (sentence, said) in placed {
        chapters[chapter_of[sentence]].extend(said);
    }
    let mut files: Vec<SaidFile> = text
        .files
        .iter()
        .map(|name| SaidFile {
            name: name.clone(),
            lines: Vec::new(),
        })
        .collect();
    for (chapter, said) in text.chapters.iter().zip(chapters) {
        let file = &mut files[chapter.file_index];
        file.lines
            .extend(chapter.title.iter().map(|title| format!("# {title}")));
        file.lines.extend(said);
    }
    files
}

pub(crate) struct Words<'p>(Analysis<'p>);

impl<'p> Words<'p> {
    pub(crate) fn new(program: &'p Program) -> Words<'p> {
        Words(Analysis::new(program))
    }

    pub(crate) fn kind(&self, written: &str) -> String {
        self.0.kind_of(&ty::Ty::parsed(written))
    }

    pub(crate) fn value(&self, name: &str) -> String {
        self.0.say_value_name(name)
    }

    pub(crate) fn procedure(&self, name: &str) -> String {
        self.0.say_proc(name)
    }

    pub(crate) fn is_choice(&self, written: &str) -> bool {
        self.0.defs.enums.contains_key(written)
    }

    pub(crate) fn option(&self, kind: &str, option: &str) -> String {
        self.0.say_option(kind, option)
    }
}
