use std::collections::HashMap;

use crate::lex::Tok;
use crate::names::{plural_word, spoken_builtin, synonyms_beside};

#[derive(Debug, Clone)]
pub struct Local {
    pub strict: String,
    pub quoted: bool,
    pub made_at: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OptionDef {
    pub kind: String,
    pub option: String,
    pub arity: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProcInfo {
    pub strict: String,
    pub arity: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Globals {
    pub kinds: HashMap<String, String>,
    pub kind_plurals: HashMap<String, String>,
    pub options: HashMap<String, Vec<OptionDef>>,
    pub quoted_options: HashMap<String, OptionDef>,
    pub constants: HashMap<String, String>,
    pub adjectives: HashMap<String, String>,
    pub procs: HashMap<String, ProcInfo>,
    pub fields: HashMap<String, String>,
    pub records: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    Main,
    Procedure,
    Adjective,
}

#[derive(Debug, Clone)]
pub struct Ctx<'g> {
    pub globals: &'g Globals,
    pub locals: Vec<Local>,
    pub area: Area,
}

pub fn word_key(words: &[String]) -> String {
    words.join(" ")
}

pub fn quoted_key(name: &str) -> String {
    format!("'{name}'")
}

pub enum NameToks {
    Words(Vec<String>),
    Quoted(String),
}

pub fn name_tokens(toks: &[Tok]) -> Option<NameToks> {
    let toks = match toks {
        [first, rest @ ..] if first.is("the") && !rest.is_empty() => rest,
        _ => toks,
    };
    match toks {
        [Tok::Quoted(name)] => Some(NameToks::Quoted(name.clone())),
        _ => {
            let words: Option<Vec<String>> =
                toks.iter().map(|t| t.word().map(str::to_string)).collect();
            words.filter(|w| !w.is_empty()).map(NameToks::Words)
        }
    }
}

impl NameToks {
    pub fn key(&self) -> String {
        match self {
            NameToks::Words(words) => word_key(words),
            NameToks::Quoted(name) => quoted_key(name),
        }
    }
}

impl Globals {
    pub fn kind_named(&self, toks: &[Tok]) -> Option<String> {
        match toks {
            [Tok::Quoted(name)] => self.kinds.values().find(|k| *k == name).cloned(),
            _ => {
                let words: Option<Vec<String>> =
                    toks.iter().map(|t| t.word().map(str::to_string)).collect();
                self.kinds.get(&word_key(&words?)).cloned()
            }
        }
    }

    pub fn kind_plural_named(&self, toks: &[Tok]) -> Option<String> {
        match toks {
            [Tok::Quoted(name), values] if values.is("values") => {
                self.kinds.values().find(|k| *k == name).cloned()
            }
            _ => {
                let words: Option<Vec<String>> =
                    toks.iter().map(|t| t.word().map(str::to_string)).collect();
                self.kind_plurals.get(&word_key(&words?)).cloned()
            }
        }
    }

    pub fn kind_words(&self) -> crate::ty::KindWords {
        self.kinds
            .iter()
            .filter(|(key, _)| !key.starts_with('\''))
            .map(|(key, strict)| (strict.clone(), key.split(' ').map(String::from).collect()))
            .collect()
    }

    pub fn add_kind(&mut self, key: &str, words: Option<&[String]>, strict: &str) {
        self.kinds.insert(key.to_string(), strict.to_string());
        if let Some(words) = words {
            let mut plural = words.to_vec();
            if let Some(last) = plural.last_mut() {
                *last = plural_word(last);
            }
            self.kind_plurals
                .insert(word_key(&plural), strict.to_string());
        }
    }

    pub fn proc_named(&self, toks: &[Tok]) -> Vec<(crate::ir::ProcRef, usize)> {
        if let [Tok::Quoted(name)] = toks {
            if name == "main" {
                return vec![(crate::ir::ProcRef::User("main".to_string()), usize::MAX)];
            }
            return self
                .procs
                .values()
                .find(|p| p.strict == *name)
                .map(|p| (crate::ir::ProcRef::User(p.strict.clone()), p.arity))
                .or_else(|| {
                    crate::names::builtin(name)
                        .filter(|b| spoken_builtin(&[b.name.to_string()]).is_some())
                        .map(|b| (crate::ir::ProcRef::Builtin(b.name), b.arity))
                })
                .into_iter()
                .collect();
        }
        let Some(words) = toks
            .iter()
            .map(|t| t.word().map(str::to_string))
            .collect::<Option<Vec<String>>>()
        else {
            return Vec::new();
        };
        let mut named: Vec<(crate::ir::ProcRef, usize)> = self
            .procs
            .get(&word_key(&words))
            .map(|info| (crate::ir::ProcRef::User(info.strict.clone()), info.arity))
            .into_iter()
            .collect();
        if named.is_empty() {
            named.extend(
                spoken_builtin(&words).map(|b| (crate::ir::ProcRef::Builtin(b.name), b.arity)),
            );
        }
        let named_already = !named.is_empty();
        named.extend(
            synonyms_beside(&words, named_already)
                .into_iter()
                .map(|b| (crate::ir::ProcRef::Builtin(b.name), b.arity)),
        );
        named
    }
}

impl<'g> Ctx<'g> {
    pub fn local(&self, name: &NameToks) -> Option<&Local> {
        self.locals.iter().rev().find(|local| match name {
            NameToks::Words(words) => {
                !local.quoted && local.strict == crate::names::lower_name(words)
            }
            NameToks::Quoted(strict) => local.strict == *strict,
        })
    }

    pub fn with_local(&self, bound: crate::ir::Bound) -> Ctx<'g> {
        self.with_local_made(bound, None)
    }

    pub fn with_local_at(&self, bound: crate::ir::Bound, sentence: usize) -> Ctx<'g> {
        self.with_local_made(bound, Some(sentence))
    }

    fn with_local_made(&self, bound: crate::ir::Bound, made_at: Option<usize>) -> Ctx<'g> {
        let mut next = self.clone();
        next.locals.push(Local {
            strict: bound.strict,
            quoted: bound.quoted,
            made_at,
        });
        next
    }

    pub fn maker_of(&self, strict: &str) -> Option<usize> {
        self.locals
            .iter()
            .rev()
            .find(|local| local.strict == strict)
            .and_then(|local| local.made_at)
    }
}
