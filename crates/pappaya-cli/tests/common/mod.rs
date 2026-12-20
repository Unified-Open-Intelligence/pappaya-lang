use pappaya_cli::conformance::Workspace;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub struct Scratch {
    workspace: Workspace,
}

impl Scratch {
    pub fn new() -> Scratch {
        Scratch {
            workspace: Workspace::create_in(&std::env::temp_dir())
                .expect("a scratch directory of its own"),
        }
    }

    pub fn dir(&self) -> &Path {
        self.workspace.folder()
    }

    pub fn inside(&self, name: &str) -> Option<PathBuf> {
        let relative = Path::new(name);
        let plain = !name.is_empty()
            && relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)));
        plain.then(|| self.dir().join(relative))
    }

    pub fn file(&self, name: &str, text: &str) -> PathBuf {
        let file_path = self.inside(name).unwrap_or_else(|| {
            panic!("`{name}` is not a plain relative path inside the scratch folder")
        });
        if let Some(parent) = file_path.parent() {
            fs::create_dir_all(parent).expect("scratch subfolder");
        }
        fs::write(&file_path, text).expect("scratch file");
        file_path
    }
}
