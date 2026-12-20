use std::fs;
use std::path::{Path, PathBuf};

pub struct Case {
    pub dir: PathBuf,
    pub name: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EnglishSource {
    File,
    Folder,
    Says,
}

impl Case {
    pub fn load(path: &Path) -> Self {
        Self {
            dir: path.parent().expect("case folder").to_path_buf(),
            name: path
                .file_stem()
                .expect("stem")
                .to_string_lossy()
                .into_owned(),
            lines: fs::read_to_string(path)
                .expect("readable case")
                .lines()
                .map(String::from)
                .collect(),
        }
    }

    pub fn tagged(&self, tag: &str) -> Vec<String> {
        self.lines
            .iter()
            .filter_map(|line| {
                line.strip_prefix(tag)
                    .map(|rest| rest.strip_prefix(' ').unwrap_or(rest).to_string())
            })
            .collect()
    }

    pub fn accepted(&self) -> bool {
        self.lines.iter().any(|line| line == "expect: accept")
    }

    pub fn english_source(&self) -> EnglishSource {
        let dir = &self.dir;
        if dir.join(format!("{}.pap", self.name)).exists() {
            EnglishSource::File
        } else if dir.join(&self.name).is_dir() {
            EnglishSource::Folder
        } else {
            EnglishSource::Says
        }
    }

    pub fn strict_program(&self) -> Option<String> {
        let papx = self.dir.join(format!("{}.papx", self.name));
        if papx.exists() {
            return Some(fs::read_to_string(papx).expect("readable strict program"));
        }
        let lines = self.tagged("strict:");
        (!lines.is_empty()).then(|| lines.join("\n") + "\n")
    }

    pub fn named(&self, tag: &str) -> Vec<(String, String)> {
        self.tagged(tag)
            .iter()
            .map(|file| {
                let (name, text) = file.split_once(' ').unwrap_or((file.as_str(), ""));
                (name.to_string(), text.replace("\\n", "\n"))
            })
            .collect()
    }

    pub fn input(&self) -> String {
        self.tagged("input:")
            .iter()
            .map(|line| format!("{line}\n"))
            .collect()
    }

    pub fn status(&self) -> i32 {
        self.tagged("status:")
            .first()
            .map_or(0, |s| s.parse().expect("a status"))
    }

    pub fn strict_error(&self) -> String {
        match self.tagged("strict-error:").is_empty() {
            true => self.stream_text("error:", "error"),
            false => self.stream_text("strict-error:", "error"),
        }
    }

    pub fn stream_text(&self, tag: &str, stream: &str) -> String {
        let lines = self.tagged(tag);
        let unended = self
            .tagged("no line end:")
            .iter()
            .any(|named| named == stream);
        match lines.is_empty() {
            true => String::new(),
            false if unended => lines.join("\n"),
            false => lines.join("\n") + "\n",
        }
    }
}

pub const STRICT_FILE: &str = "main.papx";

pub fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/english-conformance")
}

pub fn cases() -> Vec<Case> {
    let mut paths: Vec<PathBuf> = fs::read_dir(cases_dir())
        .expect("conformance folder")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "expect"))
        .collect();
    paths.sort();
    paths.iter().map(|path| Case::load(path)).collect()
}
