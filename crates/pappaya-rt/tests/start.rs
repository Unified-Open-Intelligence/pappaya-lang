use std::io;
use std::process::ExitCode;
use std::sync::Mutex;
use std::thread::{self, JoinHandle, ThreadId};

use pappaya_rt::{Cx, EXIT_ABORT, Program, Source, launch_thread, run_with};

const STRICT: Source = Source {
    path: "main.papx",
    text: "",
    lines: &[],
    sentences: None,
};
const ENGLISH: Source = Source {
    path: "app/main.pap",
    text: "",
    lines: &[],
    sentences: Some(&[pappaya_rt::Sentence {
        shown: "main.pap, sentence 1 (main.pap:1:1): Say \"hi\".",
        file: "main.pap",
        chapter: None,
        number: 1,
        range: pappaya_rt::site(1, 1, 1, 10),
    }]),
};
const REFUSED: &str = "the system refused a thread with the 1024 MiB stack that 10000 nested calls need (R17): no thread for you; the program did not start";

static GRANTED_RAN_ON: Mutex<Option<ThreadId>> = Mutex::new(None);
static REFUSED_RAN_ON: Mutex<Option<ThreadId>> = Mutex::new(None);
static GRANTED_STACK: Mutex<Option<usize>> = Mutex::new(None);
static REFUSED_STACK: Mutex<Option<usize>> = Mutex::new(None);

fn granted(_: &mut Cx<'_>) -> u8 {
    *GRANTED_RAN_ON.lock().expect("the record") = Some(thread::current().id());
    7
}

fn refused(_: &mut Cx<'_>) -> u8 {
    *REFUSED_RAN_ON.lock().expect("the record") = Some(thread::current().id());
    7
}

fn granting(stack_bytes: usize, program: Program) -> io::Result<JoinHandle<u8>> {
    *GRANTED_STACK.lock().expect("the record") = Some(stack_bytes);
    launch_thread(stack_bytes, program)
}

fn refusing(stack_bytes: usize, _: Program) -> io::Result<JoinHandle<u8>> {
    *REFUSED_STACK.lock().expect("the record") = Some(stack_bytes);
    Err(io::Error::other("no thread for you"))
}

#[test]
fn a_program_runs_on_its_own_thread_with_a_one_gib_stack() {
    let mut said = Vec::new();
    assert_eq!(
        run_with(granting, STRICT, &mut said, granted),
        ExitCode::from(7)
    );
    assert_eq!(*GRANTED_STACK.lock().expect("the record"), Some(1 << 30));
    let ran_on = GRANTED_RAN_ON
        .lock()
        .expect("the record")
        .expect("main ran");
    assert_ne!(ran_on, thread::current().id());
    assert!(said.is_empty());
}

#[test]
fn a_program_does_not_start_when_the_system_refuses_its_thread() {
    let mut said = Vec::new();
    assert_eq!(
        run_with(refusing, STRICT, &mut said, refused),
        ExitCode::from(EXIT_ABORT)
    );
    assert_eq!(*REFUSED_STACK.lock().expect("the record"), Some(1 << 30));
    assert_eq!(*REFUSED_RAN_ON.lock().expect("the record"), None);
    assert_eq!(
        String::from_utf8(said).expect("text"),
        format!("error: {REFUSED}\n")
    );
}

#[test]
fn an_english_program_refused_its_thread_names_its_path_and_no_sentence() {
    let mut said = Vec::new();
    assert_eq!(
        run_with(refusing, ENGLISH, &mut said, refused),
        ExitCode::from(EXIT_ABORT)
    );
    assert_eq!(
        String::from_utf8(said).expect("text"),
        format!("pappaya: app/main.pap: {REFUSED}; there is no sentence to point at\n")
    );
}
