use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::Path;

use crate::ENGLISH_EXTENSION;

pub const MAIN_FILE: &str = "main.pap";

#[derive(Debug)]
pub enum FolderProblem {
    Unreadable(io::Error),
    NotUtf8(OsString),
    NoMain,
}

pub fn english_files_in(folder: &Path) -> Result<Vec<String>, FolderProblem> {
    let entries = fs::read_dir(folder).map_err(FolderProblem::Unreadable)?;
    let not_folders = entries.filter(|entry| {
        !entry
            .as_ref()
            .is_ok_and(|e| fs::metadata(e.path()).is_ok_and(|m| m.is_dir()))
    });
    english_file_names(not_folders.map(|entry| entry.map(|e| e.file_name())))
}

pub fn english_file_names(
    entries: impl IntoIterator<Item = io::Result<OsString>>,
) -> Result<Vec<String>, FolderProblem> {
    let mut names = Vec::new();
    for entry in entries {
        let name = entry.map_err(FolderProblem::Unreadable)?;
        if is_hidden(&name) || Path::new(&name).extension() != Some(OsStr::new(ENGLISH_EXTENSION)) {
            continue;
        }
        names.push(name.into_string().map_err(FolderProblem::NotUtf8)?);
    }
    if !names.iter().any(|name| name == MAIN_FILE) {
        return Err(FolderProblem::NoMain);
    }
    names.sort_by_key(|name| (name != MAIN_FILE, name.clone()));
    Ok(names)
}

fn is_hidden(name: &OsStr) -> bool {
    name.as_encoded_bytes().first() == Some(&b'.')
}
