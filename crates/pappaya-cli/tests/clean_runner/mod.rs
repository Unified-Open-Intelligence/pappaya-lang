use pappaya_cli::conformance::Workspace;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const SHELL: &str = "/bin/sh";
const TOOLS_KEPT_OUT: [&str; 2] = ["rustc", "pappaya"];
const TOOL_LEFT_IN: &str = "sh";
const SECOND_TEMPORARY_HOME: &str = "/tmp";

pub fn outside(checkout: &Path) -> Result<PathBuf, String> {
    [std::env::temp_dir(), PathBuf::from(SECOND_TEMPORARY_HOME)]
        .iter()
        .filter_map(|candidate| std::path::absolute(candidate).ok()?.canonicalize().ok())
        .find(|candidate| !candidate.starts_with(checkout))
        .ok_or_else(|| "no temporary folder lies outside the checkout".to_string())
}

pub fn spellings(folder: &Path) -> Result<[PathBuf; 2], String> {
    let canonical = folder
        .canonicalize()
        .map_err(|e| format!("cannot find {}: {e}", folder.display()))?;
    Ok([folder.to_path_buf(), canonical])
}

pub fn inside(folder: &Path, kept_out: &[PathBuf]) -> Option<String> {
    let canonical = match folder.canonicalize() {
        Ok(canonical) => canonical,
        Err(e) => return Some(format!("cannot find {}: {e}", folder.display())),
    };
    kept_out
        .iter()
        .find(|place| canonical.starts_with(place))
        .map(|place| format!("{} lies inside {}", canonical.display(), place.display()))
}

fn assignment(name: &str, value: impl AsRef<OsStr>) -> OsString {
    let mut assignment = OsString::from(format!("{name}="));
    assignment.push(value);
    assignment
}

fn shown(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(unix)]
fn link_the_shell(tools: &Path) -> Result<(), String> {
    std::os::unix::fs::symlink(SHELL, tools.join(TOOL_LEFT_IN))
        .map_err(|e| format!("cannot link `{TOOL_LEFT_IN}` into the clean run's tools: {e}"))
}

#[cfg(not(unix))]
fn link_the_shell(_: &Path) -> Result<(), String> {
    Err(format!("a clean run links `{SHELL}`, which only Unix has"))
}

pub struct Clean {
    pub folder: Workspace,
    pub home: Workspace,
    pub temporary: Workspace,
    tools: Option<Workspace>,
    search_path: OsString,
}

impl Clean {
    pub fn new(parent: &Path, system_path: Option<&str>) -> Result<Clean, String> {
        let (tools, search_path) = match system_path {
            Some(system_path) => (None, OsString::from(system_path)),
            None => {
                let tools = Workspace::create_in(parent)?;
                link_the_shell(tools.folder())?;
                let own = tools.folder().as_os_str().to_os_string();
                (Some(tools), own)
            }
        };
        Ok(Clean {
            folder: Workspace::create_in(parent)?,
            home: Workspace::create_in(parent)?,
            temporary: Workspace::create_in(parent)?,
            tools,
            search_path,
        })
    }

    pub fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new("/usr/bin/env");
        command
            .arg("-i")
            .arg(assignment("HOME", self.home.folder()))
            .arg(assignment("TMPDIR", self.temporary.folder()))
            .arg(assignment("PATH", &self.search_path))
            .arg(program)
            .current_dir(self.folder.folder())
            .stdin(Stdio::null());
        command
    }

    fn found(&self, tool: &str) -> Result<Output, String> {
        self.command("/bin/sh")
            .args(["-c", "command -v \"$0\"", tool])
            .output()
            .map_err(|e| format!("sh does not start under the stripped environment: {e}"))
    }

    pub fn problems(&self, kept_out: &[PathBuf]) -> Vec<String> {
        let mut problems = Vec::new();
        match self.found(TOOL_LEFT_IN) {
            Ok(found) if found.status.success() && !found.stdout.is_empty() => {}
            Ok(_) => problems.push(format!(
                "the stripped environment cannot find `{TOOL_LEFT_IN}`, so it proves nothing"
            )),
            Err(problem) => problems.push(problem),
        }
        for tool in TOOLS_KEPT_OUT {
            match self.found(tool) {
                Ok(found) if !found.status.success() && found.stdout.is_empty() => {}
                Ok(found) => problems.push(format!(
                    "`command -v {tool}` found {:?} under the stripped environment",
                    shown(&found.stdout)
                )),
                Err(problem) => problems.push(problem),
            }
        }
        problems.extend(
            [&self.folder, &self.home, &self.temporary]
                .into_iter()
                .chain(&self.tools)
                .filter_map(|made| inside(made.folder(), kept_out)),
        );
        problems
    }
}
