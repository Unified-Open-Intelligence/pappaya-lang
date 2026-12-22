use super::{Files, Input, one_file};
use crate::english_cases::{EnglishSource, cases};
use crate::english_example_runs::english_example_runs;
use crate::example_runs::EXAMPLE_RUNS;
use crate::guide_examples::{Language, all_examples};
use crate::root::repo_root;
use pappaya_cli::commands::said_lines;
use pappaya_english::{SourceFile, check, english_files_in, say_back};
use pappaya_syntax::parse;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub struct Sample {
    pub name: String,
    pub source: Vec<SourceFile>,
    pub inputs: Vec<Input>,
    pub supplement: bool,
}

fn strict_source(name: &str, strict: &str) -> Vec<SourceFile> {
    let tree = parse(strict).expect("accepted strict program");
    pappaya_check::check(&tree).expect("checked strict program");
    let files = one_file(name, &said_lines(&say_back(&tree)));
    assert!(
        check(&files)
            .expect("E13 accepts the strict say-back")
            .matches_strict(&tree)
    );
    files
}

fn files(pairs: Vec<(String, String)>) -> Files {
    pairs
        .into_iter()
        .map(|(name, bytes)| (PathBuf::from(name), bytes.into_bytes()))
        .collect()
}

fn conformance(out: &mut Vec<Sample>) {
    let mut counts = [0; 3];
    for case in cases().into_iter().filter(|case| case.accepted()) {
        let file = format!("{}.pap", case.name);
        let source = match case.english_source() {
            EnglishSource::File => {
                counts[0] += 1;
                one_file(&file, &fs::read_to_string(case.dir.join(&file)).unwrap())
            }
            EnglishSource::Folder => {
                counts[1] += 1;
                let folder = case.dir.join(&case.name);
                let names = english_files_in(&folder).expect("a valid English folder");
                assert!(names.len() >= 2);
                names
                    .into_iter()
                    .map(|name| SourceFile {
                        text: fs::read_to_string(folder.join(&name)).unwrap(),
                        name,
                    })
                    .collect()
            }
            EnglishSource::Says => {
                counts[2] += 1;
                let files = one_file(&file, &(case.tagged("says:").join("\n") + "\n"));
                let tree = parse(&case.strict_program().expect("a strict-first case")).unwrap();
                assert!(check(&files).unwrap().matches_strict(&tree));
                files
            }
        };
        out.push(Sample {
            name: format!("spec/english-conformance/{}", case.name),
            source,
            inputs: vec![Input {
                args: case.tagged("argument:"),
                stdin: case.input().into_bytes(),
                files: files(case.named("file:")),
                expected: Some((
                    case.status(),
                    case.stream_text("output:", "output"),
                    case.stream_text("error:", "error"),
                )),
            }],
            supplement: false,
        });
    }
    assert_eq!(counts, [205, 1, 92]);
}

fn directory(folder: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    paths
}

fn examples(out: &mut Vec<Sample>) {
    let examples = repo_root().join("examples");
    let data: Files = directory(&examples.join("data"))
        .into_iter()
        .map(|path| {
            (
                path.strip_prefix(&examples).unwrap().to_owned(),
                fs::read(&path).unwrap(),
            )
        })
        .collect();
    let input = |args: &[&str], stdin: Option<&str>, expected| Input {
        args: args.iter().map(|s| s.to_string()).collect(),
        stdin: stdin
            .map(|file| data[Path::new(file)].clone())
            .unwrap_or_default(),
        files: data.clone(),
        expected,
    };
    let mut fixtures = std::collections::BTreeMap::<String, Vec<Input>>::new();
    for run in EXAMPLE_RUNS {
        fixtures.entry(run.program.into()).or_default().push(input(
            run.args,
            run.stdin,
            Some((run.status, run.stdout.into(), run.stderr.into())),
        ));
    }
    for run in english_example_runs() {
        fixtures.entry(run.program.into()).or_default().push(input(
            run.args,
            run.stdin,
            Some((run.status, run.stdout.into(), run.stderr.into())),
        ));
    }
    fixtures
        .get_mut("times-table.pap")
        .unwrap()
        .push(input(&["9223372036854775807"], None, None));
    for path in directory(&examples) {
        let name = path.file_name().unwrap().to_str().unwrap();
        let source = match path.extension().and_then(|s| s.to_str()) {
            Some("pap") => one_file(name, &fs::read_to_string(&path).unwrap()),
            Some("papx") => {
                strict_source(&name[..name.len() - 1], &fs::read_to_string(&path).unwrap())
            }
            _ => continue,
        };
        out.push(Sample {
            name: format!("examples/{name}"),
            source,
            inputs: fixtures
                .remove(name)
                .unwrap_or_else(|| panic!("missing fixtures for {name}")),
            supplement: false,
        });
    }
    assert!(fixtures.is_empty(), "fixtures without example programs");
}

fn guide(out: &mut Vec<Sample>) {
    let mut counts = [0; 5];
    for entry in all_examples() {
        let inputs = vec![Input {
            stdin: entry.stdin.unwrap_or_default().into_bytes(),
            args: entry.args.unwrap_or_default(),
            files: files(entry.files),
            expected: None,
        }];
        let strict = entry.language == Language::Strict;
        if entry.status.expect("guide status") == 3 {
            counts[if strict { 4 } else { 3 }] += 1;
            if strict {
                if let Ok(tree) = parse(&entry.program) {
                    assert!(pappaya_check::check(&tree).is_err());
                }
            } else {
                assert!(check(&one_file("example.pap", &entry.program)).is_err());
            }
        } else {
            let source = if strict {
                counts[2] += 1;
                strict_source("example.pap", &entry.program)
            } else {
                counts[0] += 1;
                one_file("example.pap", &entry.program)
            };
            out.push(Sample {
                name: entry.location.clone(),
                source,
                inputs: inputs.clone(),
                supplement: strict,
            });
        }
        for (case, english) in entry.english {
            counts[1] += 1;
            out.push(Sample {
                name: format!("{} draft {case}", entry.location),
                source: one_file(&format!("{case}.pap"), &english),
                inputs: inputs.clone(),
                supplement: false,
            });
        }
    }
    assert_eq!(counts, [41, 20, 78, 12, 14]);
}

pub fn corpus() -> Vec<Sample> {
    let mut out = Vec::new();
    conformance(&mut out);
    examples(&mut out);
    guide(&mut out);
    let names: BTreeSet<_> = out.iter().map(|sample| &sample.name).collect();
    assert_eq!(names.len(), out.len());
    assert!(out.iter().all(|sample| !sample.inputs.is_empty()));
    out
}
