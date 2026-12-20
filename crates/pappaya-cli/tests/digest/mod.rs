use std::path::Path;
use std::process::{Command, Stdio};

pub fn sha256(file: &Path) -> String {
    let mut command = if cfg!(target_os = "macos") {
        let mut command = Command::new("/usr/bin/shasum");
        command.args(["-a", "256"]);
        command
    } else {
        Command::new("sha256sum")
    };
    let summed = command
        .arg(file)
        .stdin(Stdio::null())
        .output()
        .expect("a SHA-256 tool starts");
    assert!(
        summed.status.success(),
        "{}",
        String::from_utf8_lossy(&summed.stderr)
    );
    String::from_utf8_lossy(&summed.stdout)
        .split_whitespace()
        .next()
        .expect("a digest")
        .to_string()
}
