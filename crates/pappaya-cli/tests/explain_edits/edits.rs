use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::LazyLock;

const WORDS: &str = "Say Print Show
say print show
more greater less fewer
More Greater Less Fewer
above below
least most
included excluded
before after
over under
is was
are were
kept dropped
result outcome
failure success
pass fail merit
Give Say
give say
true false
True False
and or
either both
some no
any every
first last
each all
If Otherwise
if otherwise
Let Start Set
let start set
Increase Decrease
increase decrease
Add Subtract
add subtract
plus minus
times divided
number decimal text
numbers decimals texts
on off
0 1 2 3 4 5 6 7 8 9 10 12 13 49 50 51 69 70 71";

type Words = BTreeMap<&'static str, BTreeSet<&'static str>>;

pub(super) static SUBSTITUTIONS: LazyLock<Words> = LazyLock::new(|| {
    let mut words = Words::new();
    for group in WORDS.lines() {
        for word in group.split_whitespace() {
            words
                .entry(word)
                .or_default()
                .extend(group.split_whitespace().filter(|&other| word != other));
        }
    }
    assert_eq!(words.len(), 104);
    assert_eq!(words.values().map(BTreeSet::len).sum::<usize>(), 466);
    words
});

#[derive(Debug)]
pub struct Edit {
    pub range: Range<usize>,
    pub replacement: &'static str,
}

impl Edit {
    pub fn apply(&self, text: &str) -> String {
        let mut changed = text.to_owned();
        changed.replace_range(self.range.clone(), self.replacement);
        changed
    }
}

pub fn edited_sources(text: &str) -> Vec<Edit> {
    let mut edits = Vec::new();
    let mut start = 0;
    for (offset, ch) in text.char_indices().chain([(text.len(), '\0')]) {
        for replacement in ["(", ")"] {
            edits.push(Edit {
                range: offset..offset,
                replacement,
            });
        }
        if matches!(ch, '(' | ')') {
            edits.push(Edit {
                range: offset..offset + 1,
                replacement: "",
            });
        }
        if !(ch.is_alphanumeric() || ch == '_') {
            if let Some(words) = SUBSTITUTIONS.get(&text[start..offset]) {
                for replacement in words {
                    edits.push(Edit {
                        range: start..offset,
                        replacement,
                    });
                }
            }
            start = offset + ch.len_utf8();
        }
    }
    edits
}
