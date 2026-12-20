use crate::lex::lex;
use crate::program::colon_message;
use crate::refusal::{GCode, Refusal};
use crate::text::Sentence;

#[derive(Debug, Clone)]
pub struct Step {
    pub sentence: usize,
    pub children: Vec<Step>,
    pub owns_nothing: bool,
}

pub struct Built {
    pub steps: Vec<Step>,
    pub refusals: Vec<Refusal>,
}

struct Builder<'a> {
    sentences: &'a [&'a Sentence],
    at: usize,
    refusals: Vec<Refusal>,
    strays: usize,
}

fn starts_with(sentence: &Sentence, first: &[&str]) -> bool {
    let tokens = lex(&sentence.body);
    tokens.len() >= first.len() && first.iter().zip(&tokens).all(|(want, tok)| tok.is(want))
}

const NO_OWNER: &str = "this numbered line has no sentence ending in a colon to own it";

pub const OWNS_STEPS: &str =
    "a sentence that ends with a colon owns numbered steps, and this one has none";

fn starts_otherwise(sentence: &Sentence) -> bool {
    starts_with(sentence, &["otherwise"])
}

const STEP_OWNERS: [&str; 6] = ["if", "otherwise", "for", "while", "depending", "to"];

pub fn in_one_chapter(one: &Sentence, other: &Sentence) -> bool {
    one.file_index == other.file_index && one.place.chapter == other.place.chapter
}

fn may_own_steps(sentence: &Sentence) -> bool {
    STEP_OWNERS
        .iter()
        .any(|first| starts_with(sentence, &[first]))
}

impl<'a> Builder<'a> {
    fn owned(&mut self, owner: &Sentence, may_own: bool) -> (Vec<Step>, bool) {
        let prefix = owner.step.clone().unwrap_or_default();
        let cases = starts_with(owner, &["depending", "on"]);
        let strays = self.strays;
        let refused = self.refusals.len();
        let steps = self.steps(owner, &prefix, cases);
        if !steps.is_empty() {
            return (steps, false);
        }
        if self.strays == strays || !may_own {
            return (steps, true);
        }
        let message = format!(
            "{OWNS_STEPS}: the numbered line under it stands where {} belongs",
            number_text(&prefix, 1)
        );
        self.refusals.truncate(refused);
        self.refusals
            .push(Refusal::at_sentence(GCode::G0007, owner, message));
        (steps, false)
    }

    fn step(&mut self, sentence: &Sentence) -> Step {
        self.at += 1;
        let may_own = may_own_steps(sentence);
        if sentence.colon && !may_own {
            let message = colon_message(&lex(&sentence.body), true);
            self.refusals
                .push(Refusal::at_sentence(GCode::G0007, sentence, message));
        }
        let (children, owns_nothing) = if sentence.colon {
            let (children, empty) = self.owned(sentence, may_own);
            (children, empty && may_own)
        } else {
            (Vec::new(), false)
        };
        Step {
            sentence: sentence.id,
            children,
            owns_nothing,
        }
    }

    fn steps(&mut self, owner: &Sentence, prefix: &[u32], cases: bool) -> Vec<Step> {
        let mut out = Vec::new();
        let mut expected = 1;
        while let Some(sentence) = self.sentences.get(self.at).copied() {
            if !in_one_chapter(owner, sentence) {
                break;
            }
            let Some(number) = &sentence.step else { break };
            if !number.starts_with(prefix) {
                break;
            }
            if number.len() != prefix.len() + 1 {
                if number.len() == prefix.len() {
                    break;
                }
                self.stray(sentence, NO_OWNER.to_string());
                continue;
            }
            let last = number[prefix.len()];
            let repeated = !cases
                && expected > 1
                && last.checked_add(1) == Some(expected)
                && starts_otherwise(sentence);
            if last == expected {
                if !cases && expected > 1 && starts_otherwise(sentence) {
                    self.refusals.push(Refusal::at_sentence(
                        GCode::G0007,
                        sentence,
                        format!(
                            "an Otherwise repeats the number of the If it belongs to, and that number is {}",
                            number_text(prefix, expected - 1)
                        ),
                    ));
                }
                expected += 1;
            } else if !repeated {
                let message = format!(
                    "steps count up by one from 1 under their owner, and this step stands where {} belongs",
                    number_text(prefix, expected)
                );
                self.stray(sentence, message);
                continue;
            }
            let step = self.step(sentence);
            out.push(step);
        }
        out
    }

    fn stray(&mut self, sentence: &Sentence, message: String) {
        self.refusals
            .push(Refusal::at_sentence(GCode::G0007, sentence, message));
        self.strays += 1;
        self.at += 1;
    }

    fn top(&mut self) -> Vec<Step> {
        let mut out = Vec::new();
        while let Some(sentence) = self.sentences.get(self.at).copied() {
            if sentence.step.is_some() {
                self.stray(sentence, NO_OWNER.to_string());
                continue;
            }
            let step = self.step(sentence);
            out.push(step);
        }
        out
    }
}

fn number_text(prefix: &[u32], last: u32) -> String {
    prefix
        .iter()
        .chain(std::iter::once(&last))
        .map(|n| format!("{n}."))
        .collect()
}

pub fn build(sentences: &[&Sentence]) -> Built {
    let mut builder = Builder {
        sentences,
        at: 0,
        refusals: Vec::new(),
        strays: 0,
    };
    let steps = builder.top();
    Built {
        steps,
        refusals: builder.refusals,
    }
}
