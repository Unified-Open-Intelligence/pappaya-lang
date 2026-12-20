use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use pappaya_diag::Code;
use pappaya_rust::runtime::{FILES, ROOT};

fn runtime_sources() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../pappaya-rt/src")
}

#[test]
fn the_embedded_runtime_is_every_source_file_of_pappaya_rt() {
    let on_disk: BTreeSet<String> = fs::read_dir(runtime_sources())
        .expect("the runtime sources")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.ends_with(".rs"))
        .collect();
    let embedded: BTreeSet<String> = FILES.iter().map(|(name, _)| (*name).to_string()).collect();
    assert_eq!(embedded, on_disk);
    assert!(embedded.contains(ROOT));
    for (name, text) in FILES {
        let disk = fs::read_to_string(runtime_sources().join(name)).expect("a runtime file");
        assert_eq!(text, disk, "{name} differs from the embedded copy");
    }
}

#[test]
fn the_runtime_aborts_with_the_codes_of_the_spec() {
    let runtime: Vec<(&str, &str)> = pappaya_rt::CODES
        .iter()
        .map(|code| (code.id, code.rule))
        .collect();
    let spec: Vec<(&str, &str)> = Code::ALL
        .iter()
        .filter(|code| code.id().starts_with('R'))
        .map(|code| (code.id(), code.rule()))
        .collect();
    assert_eq!(runtime, spec);
}
