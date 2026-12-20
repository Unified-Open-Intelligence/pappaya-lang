use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::OnceLock;

pub fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("permissions set");
}

pub fn bypasses_permissions() -> bool {
    static BYPASSED: OnceLock<bool> = OnceLock::new();
    *BYPASSED.get_or_init(|| {
        let probe = std::env::temp_dir().join(format!("pappaya-probe-{}", std::process::id()));
        let _ = fs::remove_file(&probe);
        fs::write(&probe, "probe").expect("probe written");
        set_mode(&probe, 0o000);
        let bypassed = fs::read(&probe).is_ok();
        let _ = fs::remove_file(&probe);
        bypassed
    })
}
