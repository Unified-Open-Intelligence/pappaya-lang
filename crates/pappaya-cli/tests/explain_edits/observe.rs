use super::attribution::rendered;
use super::{Files, Input, Reading};
use crate::common::{Scratch, text};
use crate::{bounded, command};
use pappaya_english::Said;
use pappaya_interp::{Abort, Halt, Stopped, SystemHost, Value, run_main_limited};
use pappaya_rust::build::CACHE_VARIABLE;
use serde_json::json;
use std::cell::RefCell;
use std::fs;
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;

const LIMIT: usize = 1 << 20;

#[derive(Debug, PartialEq, Clone)]
pub struct Raw {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: i32,
    files: Files,
}

#[derive(Debug, Clone)]
pub struct Observation {
    pub raw: Raw,
    pub stderr: Vec<u8>,
    pub diagnostic: String,
    outcome: Result<Value, Abort>,
    site: Option<Said>,
}

fn same_result(first: &Result<Value, Abort>, second: &Result<Value, Abort>) -> bool {
    match (first, second) {
        (Ok(a), Ok(b)) => same_value(a, b),
        (Err(a), Err(b)) => a == b,
        _ => false,
    }
}

fn same_items(a: &[Value], b: &[Value]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_value(x, y))
}

fn same_value(a: &Value, b: &Value) -> bool {
    pappaya_syntax::deep(|| match (a, b) {
        (Value::Float(x), Value::Float(y)) => x.to_bits() == y.to_bits(),
        (Value::List(x), Value::List(y)) => same_items(x.as_slice(), y.as_slice()),
        (
            Value::Record {
                shape: x,
                fields: left,
            },
            Value::Record {
                shape: y,
                fields: right,
            },
        ) => x == y && same_items(left, right),
        (
            Value::Choice {
                shape: x,
                option: i,
                values: left,
            },
            Value::Choice {
                shape: y,
                option: j,
                values: right,
            },
        ) => x == y && i == j && same_items(left, right),
        (Value::Option(Some(x)), Value::Option(Some(y)))
        | (Value::Result(Ok(x)), Value::Result(Ok(y)))
        | (Value::Result(Err(x)), Value::Result(Err(y))) => same_value(x, y),
        _ => a == b,
    })
}

impl Observation {
    pub fn abort(&self) -> &Abort {
        self.outcome.as_ref().unwrap_err()
    }

    pub fn abort_mut(&mut self) -> &mut Abort {
        self.outcome.as_mut().unwrap_err()
    }

    fn consistent(&self) -> bool {
        let expected = match (&self.outcome, &self.site) {
            (Err(abort), Some(owner)) => rendered(abort, owner),
            (Ok(_), None) => String::new(),
            _ => return false,
        };
        self.diagnostic == expected
            && self.raw.stderr == [self.stderr.as_slice(), expected.as_bytes()].concat()
    }

    pub fn same_behaviour(&self, other: &Self) -> bool {
        let identity = |site: &Said| {
            (
                site.place.file.clone(),
                site.place.chapter.clone(),
                site.place.number,
            )
        };
        self.consistent()
            && other.consistent()
            && self.raw.status == other.raw.status
            && self.raw.stdout == other.raw.stdout
            && self.raw.files == other.raw.files
            && self.stderr == other.stderr
            && same_result(&self.outcome, &other.outcome)
            && self.site.as_ref().map(identity) == other.site.as_ref().map(identity)
    }
}

#[derive(Default, Clone)]
struct Captured(Rc<RefCell<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let mut bytes = self.0.borrow_mut();
        assert!(bytes.len() + data.len() <= LIMIT, "stream limit exceeded");
        bytes.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn folder(input: &Input) -> Scratch {
    let scratch = Scratch::new();
    for (name, bytes) in &input.files {
        let file = scratch.file(name.to_str().unwrap(), "");
        fs::write(file, bytes).unwrap();
    }
    scratch
}

fn contents(root: &Path) -> Files {
    let mut result = Files::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let entry_path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                dirs.push(entry_path);
            } else {
                assert!(entry.file_type().unwrap().is_file());
                assert!(entry.metadata().unwrap().len() <= LIMIT as u64);
                result.insert(
                    entry_path.strip_prefix(root).unwrap().to_owned(),
                    fs::read(entry_path).unwrap(),
                );
            }
        }
    }
    result
}

fn cli(command: &mut Command, input: &Input) -> Raw {
    let work = folder(input);
    let stdin = Scratch::new();
    let input_file = stdin.file("stdin", "");
    fs::write(&input_file, &input.stdin).unwrap();
    let child = bounded::started(
        command
            .current_dir(work.dir())
            .stdin(fs::File::open(input_file).unwrap())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    );
    let run = bounded::output(child);
    Raw {
        stdout: run.stdout,
        stderr: run.stderr,
        status: run.status.code().expect("child exited normally"),
        files: contents(work.dir()),
    }
}

fn success(command: &mut Command) -> String {
    let run = cli(command, &Input::default());
    assert!(
        run.status == 0 && run.stderr.is_empty() && run.files.is_empty(),
        "{command:?}: {run:?}, {}",
        text(&run.stderr)
    );
    String::from_utf8(run.stdout).unwrap()
}

fn check_json(path: &Path, input: &Input, observed: &Observation, owner: &Said) {
    let structured = cli(
        command::pappaya()
            .args(["run", "--diagnostics=json"])
            .arg(path)
            .args(&input.args),
        input,
    );
    assert_eq!(structured.status, observed.raw.status);
    assert_eq!(structured.stdout, observed.raw.stdout);
    assert_eq!(structured.files, observed.raw.files);
    let mut records: Vec<serde_json::Value> = std::str::from_utf8(&structured.stderr)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let p = &owner.place;
    let abort = observed.abort();
    assert_eq!(
        records.pop().unwrap(),
        json!({"version":1, "end":true, "count":1, "stopped":false})
    );
    assert_eq!(
        records.pop().unwrap(),
        json!({
            "version": 1, "stage": "run", "severity": "error", "message": abort.reason.in_english(),
            "code": abort.code.id(), "rule": format!("core:{}", abort.code.rule()),
            "file": p.file, "chapter": p.chapter, "sentence": p.number, "fix": null,
            "range": {"start":{"line":p.line, "column":p.col},
                      "end":{"line":p.line, "column":p.col as usize + owner.sentence.chars().count()}}
        })
    );
    let mut stderr = String::new();
    for record in records {
        let output = record["output"].as_str().unwrap();
        assert_eq!(record, json!({"version":1, "output":output}));
        stderr.push_str(output);
    }
    assert_eq!(stderr.as_bytes(), observed.stderr);
}

impl Reading {
    fn place(&self, folder: &Scratch) -> PathBuf {
        for file in &self.source {
            folder.file(&file.name, &file.text);
        }
        if self.source.len() == 1 {
            folder.dir().join(&self.source[0].name)
        } else {
            folder.dir().to_owned()
        }
    }

    pub fn observe(&self, input: &Input) -> Observation {
        let work = folder(input);
        let (out, err) = (Captured::default(), Captured::default());
        let mut host = SystemHost::with_streams(
            input.args.clone(),
            Cursor::new(input.stdin.clone()),
            Box::new(out.clone()),
            Box::new(err.clone()),
        )
        .working_in(work.dir().to_owned());
        let outcome = match run_main_limited(&self.strict.program, &mut host, 200_000) {
            Ok(value) => Ok(value),
            Err(Stopped::Halt(Halt::Abort(abort))) => Err(abort),
            Err(problem) => panic!("incomplete observation: {problem:?}"),
        };
        let mut stdout = out.0.take();
        let mut stderr = err.0.take();
        let mut diagnostic = String::new();
        let mut site = None;
        let status = match &outcome {
            Err(abort) => {
                let owner = self.attribution(abort);
                diagnostic = rendered(abort, &owner);
                site = Some(owner);
                2
            }
            Ok(Value::Result(Err(error))) => {
                let message = match error.as_ref() {
                    Value::Str(s) => s.clone(),
                    other => other.to_string(),
                };
                writeln!(stderr, "error: {message}").unwrap();
                1
            }
            Ok(value) => {
                let result = match value {
                    Value::Result(Ok(carried)) => carried.as_ref(),
                    other => other,
                };
                if !matches!(result, Value::Unit) {
                    writeln!(stdout, "{result}").unwrap();
                }
                0
            }
        };
        let raw = Raw {
            stdout,
            stderr: [stderr.as_slice(), diagnostic.as_bytes()].concat(),
            status,
            files: contents(work.dir()),
        };
        Observation {
            raw,
            stderr,
            diagnostic,
            outcome,
            site,
        }
    }

    pub fn replay(&self, inputs: &[Input]) -> Vec<Observation> {
        assert!(!inputs.is_empty());
        let expected: Vec<_> = inputs.iter().map(|input| self.observe(input)).collect();
        let source = Scratch::new();
        let source_file = self.place(&source);
        assert_eq!(
            success(command::pappaya().arg("explain").arg(&source_file)),
            self.explain
        );
        let built = Scratch::new();
        let binary = built.dir().join("application");
        let cache = Path::new(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache");
        assert!(
            success(
                command::pappaya()
                    .env(CACHE_VARIABLE, cache)
                    .arg("build")
                    .arg(&source_file)
                    .arg("-o")
                    .arg(&binary)
            )
            .is_empty()
        );
        for (input, observation) in inputs.iter().zip(&expected) {
            let interpreted = cli(
                command::pappaya()
                    .arg("run")
                    .arg(&source_file)
                    .args(&input.args),
                input,
            );
            let native = cli(
                command::colourless(Command::new(&binary)).args(&input.args),
                input,
            );
            assert_eq!(interpreted, native, "same-source run/build mismatch");
            assert_eq!(
                interpreted, observation.raw,
                "unaccounted bytes from the CLI"
            );
            if let Some(owner) = &observation.site {
                check_json(&source_file, input, observation, owner);
            }
        }
        expected
    }
}

#[test]
fn nested_float_observations_preserve_all_bits() {
    let outcome = |x| {
        Ok(Value::ok(Value::list_of(vec![Value::some(Value::Float(
            x,
        ))])))
    };
    let nan = f64::from_bits(0x7ff8_0000_0000_0001);
    let other_nan = f64::from_bits(0x7ff8_0000_0000_0002);
    assert!(same_result(&outcome(nan), &outcome(nan)));
    assert!(!same_result(&outcome(nan), &outcome(-nan)));
    assert!(!same_result(&outcome(nan), &outcome(other_nan)));
    assert!(!same_result(&outcome(0.0), &outcome(-0.0)));
    assert!(!same_result(
        &outcome(f64::INFINITY),
        &outcome(f64::NEG_INFINITY)
    ));
    assert!(!same_result(&outcome(1.0), &outcome(1.0 + f64::EPSILON)));
}
