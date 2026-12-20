use pappaya_english::{SourceFile, Where, read};

#[derive(Clone, Copy, PartialEq)]
enum Level {
    Top,
    Step,
}

const IFS: [(&str, &str); 2] = [("If false, say \"a\".", ""), ("If false:", "Say \"a\".")];

const OTHERWISES: [(&str, &str); 2] = [("Otherwise, say \"b\".", ""), ("Otherwise:", "Say \"b\".")];

const BETWEEN: [(&str, Option<&str>, bool); 3] = [
    ("nothing", None, true),
    ("a statement", Some("Say \"mid\"."), true),
    ("a constant", Some("The price is 1."), false),
];

struct Program {
    text: String,
    lines: usize,
}

impl Program {
    fn new(level: Level) -> Program {
        let mut program = Program {
            text: String::new(),
            lines: 0,
        };
        if level == Level::Step {
            program.line("To show:");
        }
        program
    }

    fn line(&mut self, line: &str) -> usize {
        self.text.push_str(line);
        self.text.push('\n');
        self.lines += 1;
        self.lines
    }

    fn sentence(&mut self, level: Level, number: usize, (head, step): (&str, &str)) -> usize {
        let at = match level {
            Level::Top => self.line(head),
            Level::Step => self.line(&format!("{number}. {head}")),
        };
        if !step.is_empty() {
            match level {
                Level::Top => self.line(&format!("1. {step}")),
                Level::Step => self.line(&format!("{number}.1. {step}")),
            };
        }
        at
    }

    fn end(mut self, level: Level) -> String {
        if level == Level::Step {
            self.line("Show.");
        }
        self.text
    }
}

fn refusals_of(text: &str) -> Vec<(&'static str, usize)> {
    let files = vec![SourceFile {
        name: "main.pap".to_string(),
        text: text.to_string(),
    }];
    match read(&files) {
        Ok(_) => Vec::new(),
        Err(refusal) => [refusal]
            .iter()
            .map(|refusal| match &refusal.at {
                Where::Sentence(place) => (refusal.kind.id(), place.line as usize),
                Where::Heading { line, .. } => (refusal.kind.id(), *line as usize),
            })
            .collect(),
    }
}

#[test]
fn an_otherwise_follows_its_if_only_when_no_sentence_stands_between_them() {
    let mut failures = Vec::new();
    let mut tried = 0;
    for level in [Level::Top, Level::Step] {
        for if_form in IFS {
            for otherwise in OTHERWISES {
                for (name, between, at_top_only) in BETWEEN {
                    if !at_top_only && level == Level::Step {
                        continue;
                    }
                    tried += 1;
                    let mut program = Program::new(level);
                    program.sentence(level, 1, if_form);
                    let mut wanted = Vec::new();
                    let mut number = 1;
                    if let Some(between) = between {
                        number = 2;
                        program.sentence(level, number, (between, ""));
                    }
                    let at = program.sentence(level, number, otherwise);
                    if between.is_some() {
                        wanted.push(("G0007", at));
                    }
                    let text = program.end(level);
                    let got = refusals_of(&text);
                    if got != wanted {
                        failures.push(format!("{name}: {got:?}, not {wanted:?}:\n{text}"));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(tried, BESIDE, "the programs");
}

const BESIDE: usize = 20;
