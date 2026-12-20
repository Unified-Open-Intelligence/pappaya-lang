use std::fs;
use std::path::Path;
use std::process::Command;

pub fn copy(from: &Path, to: &Path) -> Result<(), String> {
    let folder = to
        .parent()
        .ok_or_else(|| format!("{} has no folder", to.display()))?;
    fs::create_dir_all(folder).map_err(|e| format!("cannot make {}: {e}", folder.display()))?;
    let mode = fs::metadata(from)
        .map_err(|e| format!("cannot read {}: {e}", from.display()))?
        .permissions();
    let copied = Command::new("/bin/cp")
        .arg(from)
        .arg(to)
        .output()
        .map_err(|e| format!("cp does not start: {e}"))?;
    if !copied.status.success() {
        return Err(format!(
            "cp did not copy {} to {}: {}: {}",
            from.display(),
            to.display(),
            copied.status,
            String::from_utf8_lossy(&copied.stderr).trim_end()
        ));
    }
    fs::set_permissions(to, mode)
        .map_err(|e| format!("cannot give {} its original's mode: {e}", to.display()))?;
    fs::File::open(to)
        .and_then(|copy| copy.sync_all())
        .map_err(|e| format!("cannot sync {}: {e}", to.display()))
}
