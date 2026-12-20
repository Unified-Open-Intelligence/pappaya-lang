use std::fs;
use std::path::{Path, PathBuf};

use pappaya_english::{SourceFile, english_files_in};

pub fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/english-conformance")
}

pub fn written_english(name: &str) -> Option<Vec<SourceFile>> {
    written_english_in(&cases_dir(), name)
}

pub fn written_english_in(dir: &Path, name: &str) -> Option<Vec<SourceFile>> {
    let file = dir.join(format!("{name}.pap"));
    let folder = dir.join(name);
    if file.exists() {
        Some(vec![SourceFile {
            name: format!("{name}.pap"),
            text: fs::read_to_string(&file).expect("readable English"),
        }])
    } else if folder.is_dir() {
        Some(folder_files(&folder))
    } else {
        None
    }
}

fn folder_files(folder: &Path) -> Vec<SourceFile> {
    english_files_in(folder)
        .expect("a case folder holds a program the CLI would read")
        .into_iter()
        .map(|name| SourceFile {
            text: fs::read_to_string(folder.join(&name)).expect("readable file"),
            name,
        })
        .collect()
}
