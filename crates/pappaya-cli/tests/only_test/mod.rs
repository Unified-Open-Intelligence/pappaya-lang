use std::process::{Command, Stdio};

use crate::common::text;

pub fn require(name: &str) {
    let out = Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--list", "--format", "terse"])
        .stdin(Stdio::null())
        .output()
        .expect("this test binary lists its tests");
    assert!(out.status.success(), "{out:?}");
    let tests: Vec<_> = text(&out.stdout)
        .lines()
        .filter_map(|line| line.rsplit_once(": "))
        .map(|(name, _)| name.to_string())
        .collect();
    assert_eq!(tests, [name]);
}
