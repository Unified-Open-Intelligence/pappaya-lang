use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

pub fn write(file: &Path, text: &str) {
    fs::create_dir_all(file.parent().expect("the script's folder")).expect("the script's folder");
    let status = Command::new("/bin/sh")
        .args(["-c", "printf '%s' \"$1\" > \"$2\"", "write"])
        .arg(text)
        .arg(file)
        .stdin(Stdio::null())
        .status()
        .expect("a shell starts to write the script");
    assert!(
        status.success(),
        "{} was not written: {status}",
        file.display()
    );
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).expect("executable");
}
