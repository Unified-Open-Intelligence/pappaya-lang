use std::fmt;

use pappaya_diag::Span;

use crate::map::span_sentence;
use crate::refusal::{Where, one_line};
use crate::text::{self, Place, SourceFile, Text};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub place: Place,
    pub sentence: String,
}

impl fmt::Display for Said {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {}",
            Where::Sentence(self.place.clone()),
            self.sentence
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Origins {
    said: Vec<Said>,
    ends: Vec<(u32, u32)>,
    starts: Vec<Option<(u32, u32)>>,
}

impl Origins {
    pub(crate) fn new(text: &Text) -> Origins {
        Origins {
            said: text
                .sentences
                .iter()
                .map(|sentence| Said {
                    place: sentence.place.clone(),
                    sentence: one_line(&sentence.shown),
                })
                .collect(),
            ends: text.sentences.iter().map(|sentence| sentence.end).collect(),
            starts: text
                .sentences
                .iter()
                .map(|sentence| sentence.places.first().copied())
                .collect(),
        }
    }

    pub fn read(files: &[SourceFile]) -> Origins {
        Origins::new(&text::split_all(files).0)
    }

    pub fn of(&self, span: Span) -> Option<&Said> {
        self.said.get(span_sentence(span)?)
    }

    pub fn said(&self) -> &[Said] {
        &self.said
    }

    pub fn sentences_with_ends(&self) -> impl Iterator<Item = (&Said, (u32, u32))> {
        self.said.iter().zip(self.ends.iter().copied())
    }

    pub fn end_of(&self, place: &Place) -> Option<(u32, u32)> {
        let index = self.said.iter().position(|said| said.place == *place)?;
        self.ends.get(index).copied()
    }

    pub fn words_of(&self, place: &Place) -> Option<((u32, u32), (u32, u32))> {
        let index = self.said.iter().position(|said| said.place == *place)?;
        let end = *self.ends.get(index)?;
        Some((
            self.starts.get(index).copied().flatten().unwrap_or(end),
            end,
        ))
    }

    pub fn renamed(&self, file: &str, name: &str) -> Origins {
        let mut said = self.said.clone();
        for each in &mut said {
            if each.place.file == file {
                each.place.file = name.to_string();
            }
        }
        Origins {
            said,
            ends: self.ends.clone(),
            starts: self.starts.clone(),
        }
    }
}
