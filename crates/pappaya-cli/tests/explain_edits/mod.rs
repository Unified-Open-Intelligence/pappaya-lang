mod attribution;
mod corpus;
mod edits;
mod observe;

pub use corpus::corpus;
pub use edits::edited_sources;
use pappaya_cli::commands::said_lines;
use pappaya_english::{Checked, SaidFile, SourceFile, StrictCode, check};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

type Files = BTreeMap<PathBuf, Vec<u8>>;

#[derive(Default, Clone)]
pub struct Input {
    pub args: Vec<String>,
    pub stdin: Vec<u8>,
    pub files: Files,
    pub expected: Option<(i32, String, String)>,
}

impl Input {
    pub fn assert_baseline(&self, observed: &observe::Observation) {
        if let Some((status, stdout, stderr)) = &self.expected {
            assert_eq!(observed.raw.status, *status);
            assert_eq!(observed.raw.stdout, stdout.as_bytes());
            assert_eq!(observed.raw.stderr, stderr.as_bytes());
        }
    }
}

pub struct Reading {
    source: Vec<SourceFile>,
    pub explain: String,
    pub strict: StrictCode,
}

fn printed(files: &[SaidFile]) -> String {
    match files {
        [file] => said_lines(&file.lines),
        _ => files
            .iter()
            .map(|file| {
                assert_eq!(file.name.escape_debug().to_string(), file.name);
                format!("File: {}\n{}", file.name, said_lines(&file.lines))
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

fn one_file(name: &str, text: &str) -> Vec<SourceFile> {
    vec![SourceFile {
        name: name.into(),
        text: text.into(),
    }]
}

impl Reading {
    pub fn single(text: &str) -> Self {
        Self::new(one_file("main.pap", text))
    }

    pub fn new(source: Vec<SourceFile>) -> Self {
        let program = check(&source).expect("accepted corpus program");
        Self::checked(source, program)
    }

    fn checked(source: Vec<SourceFile>, program: Checked) -> Self {
        let files = program.said_back();
        let canonical: Vec<_> = files
            .iter()
            .map(|file| SourceFile {
                name: file.name.clone(),
                text: said_lines(&file.lines),
            })
            .collect();
        let again = check(&canonical).expect("E13 accepts the canonical reading");
        assert_eq!(again.said_back(), files, "the reading must be stable");
        let strict = program.in_strict_code();
        let original = pappaya_syntax::parse(&strict.text).expect("checked lowering");
        assert!(
            again.matches_strict(&original),
            "the reading must preserve the strict program"
        );
        Self {
            source,
            explain: printed(&files),
            strict,
        }
    }
}

#[derive(Default)]
struct Count {
    attempted: usize,
    words: usize,
    added: usize,
    removed: usize,
    refused: usize,
    visible: usize,
    equal: usize,
    pairs: usize,
    raw_deltas: usize,
    differences: usize,
    panics: usize,
    vocabulary: BTreeSet<(String, String)>,
}

impl Count {
    fn inventory(sample: &corpus::Sample) -> Self {
        let mut count = Self::default();
        for file in &sample.source {
            count.added += 2 * (file.text.chars().count() + 1);
            count.removed += file.text.matches(['(', ')']).count();
            for word in file
                .text
                .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
            {
                if let Some(others) = edits::SUBSTITUTIONS.get(word) {
                    count.words += others.len();
                    count
                        .vocabulary
                        .extend(others.iter().map(|&other| (word.into(), other.into())));
                }
            }
        }
        count
    }

    fn planned(&self) -> usize {
        self.words + self.added + self.removed
    }

    fn incomplete(&self) -> usize {
        self.planned() - self.refused - self.visible - self.equal
    }

    fn report(&self) -> String {
        format!(
            "planned={} attempted={} substitutions={} insertions={} deletions={} vocabulary={}/104 replacements={}/466 refused={} changed={} unchanged={} input_pairs={} raw_deltas={} mismatches={} panics={} incomplete={}",
            self.planned(),
            self.attempted,
            self.words,
            self.added,
            self.removed,
            self.vocabulary
                .iter()
                .map(|(from, _)| from)
                .collect::<BTreeSet<_>>()
                .len(),
            self.vocabulary.len(),
            self.refused,
            self.visible,
            self.equal,
            self.pairs,
            self.raw_deltas,
            self.differences,
            self.panics,
            self.incomplete()
        )
    }

    fn add(&mut self, other: Self) {
        self.attempted += other.attempted;
        self.words += other.words;
        self.added += other.added;
        self.removed += other.removed;
        self.refused += other.refused;
        self.visible += other.visible;
        self.equal += other.equal;
        self.pairs += other.pairs;
        self.raw_deltas += other.raw_deltas;
        self.differences += other.differences;
        self.panics += other.panics;
        self.vocabulary.extend(other.vocabulary);
    }
}

fn run(sample: &corpus::Sample) -> Count {
    let mut count = Count::inventory(sample);
    let mut active = String::from("baseline");
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let base = Reading::new(sample.source.clone());
        let original = base.replay(&sample.inputs);
        for (input, observed) in sample.inputs.iter().zip(&original) {
            input.assert_baseline(observed);
        }
        for (index, file) in sample.source.iter().enumerate() {
            let mut sites = BTreeSet::new();
            for edit in edited_sources(&file.text) {
                assert!(
                    sites.insert((edit.range.start, edit.range.end, edit.replacement)),
                    "duplicate edit"
                );
                active = format!(
                    "{} bytes {:?} -> {:?}",
                    file.name, edit.range, edit.replacement
                );
                count.attempted += 1;
                let mut files = sample.source.clone();
                files[index].text = edit.apply(&file.text);
                let Ok(checked) = check(&files) else {
                    count.refused += 1;
                    continue;
                };
                if printed(&checked.said_back()) != base.explain {
                    count.visible += 1;
                    continue;
                }
                let changed = Reading::checked(files, checked);
                assert_eq!(
                    base.strict.text, changed.strict.text,
                    "unmatched operation trees"
                );
                let observations = changed.replay(&sample.inputs);
                assert_eq!(observations.len(), original.len());
                for (i, (before, after)) in original.iter().zip(&observations).enumerate() {
                    count.pairs += 1;
                    if before.raw != after.raw {
                        count.raw_deltas += 1;
                        eprintln!(
                            "RAW {} {active} input {i} stderr {:?} -> {:?}",
                            sample.name,
                            std::str::from_utf8(&before.raw.stderr).unwrap(),
                            std::str::from_utf8(&after.raw.stderr).unwrap()
                        );
                    }
                    if !before.same_behaviour(after) {
                        eprintln!(
                            "MISMATCH {} {active} input {i}: {before:?} -> {after:?}",
                            sample.name
                        );
                        count.differences += 1;
                    }
                }
                count.equal += 1;
            }
        }
        assert_eq!(count.attempted, count.planned());
        assert_eq!(count.incomplete(), 0);
        assert_eq!(count.pairs, count.equal * sample.inputs.len());
    }));
    if outcome.is_err() {
        count.panics += 1;
        eprintln!("INCOMPLETE {} {active}", sample.name);
    }
    eprintln!(
        "PROGRAM {} files={} inputs={} {}",
        sample.name,
        sample.source.len(),
        sample.inputs.len(),
        count.report()
    );
    count
}

pub fn check_sample(sample: &corpus::Sample) -> usize {
    let count = run(sample);
    assert_eq!(count.panics + count.incomplete() + count.differences, 0);
    count.raw_deltas
}

pub fn sweep() {
    let samples = corpus();
    let mut failures = 0;
    for (cohort, supplement) in [("primary", false), ("strict-guide", true)] {
        let cases: Vec<_> = samples
            .iter()
            .filter(|sample| sample.supplement == supplement)
            .collect();
        assert!(!cases.is_empty());
        let next = std::sync::atomic::AtomicUsize::new(0);
        let counts = std::sync::Mutex::new(Count::default());
        std::thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| {
                    while let Some(sample) =
                        cases.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                    {
                        let counted = run(sample);
                        counts.lock().unwrap().add(counted);
                    }
                });
            }
        });
        let total = counts.into_inner().unwrap();
        eprintln!(
            "TOTAL {cohort} programs={} files={} inputs={} {}",
            cases.len(),
            cases.iter().map(|case| case.source.len()).sum::<usize>(),
            cases.iter().map(|case| case.inputs.len()).sum::<usize>(),
            total.report()
        );
        assert!(total.planned() > 0 && total.pairs > 0);
        failures += total.panics + total.incomplete() + total.differences;
    }
    assert_eq!(failures, 0);
}
