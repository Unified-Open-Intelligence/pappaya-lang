#![cfg(unix)]

use pappaya_rust::inputs::{Codegen, Found, Inputs, Linker, target_identity};
use std::fs;

#[test]
fn one_spare_descriptor_still_produces_the_same_manifest() {
    const TEST: &str = "one_spare_descriptor_still_produces_the_same_manifest";
    const CHILD: &str = "PAPPAYA_INPUTS_ONE_DESCRIPTOR";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new("/bin/sh")
            .args(["-c", r#"ulimit -n 16 && exec "$@""#, "constrained-inputs"])
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", TEST])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(String::from_utf8(output.stdout).unwrap().contains(TEST));
        return;
    }
    let root = std::env::temp_dir().join(format!("pappaya-limited-inputs-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let libs = root.join("lib/rustlib/example/lib");
    fs::create_dir_all(&libs).unwrap();
    fs::write(libs.join("a.rlib"), b"first").unwrap();
    fs::write(libs.join("b.rlib"), b"second").unwrap();
    fs::create_dir(root.join("bin")).unwrap();
    let rustc = root.join("bin/rustc");
    fs::write(&rustc, b"compiler").unwrap();
    let found = Found {
        rustc: &rustc,
        version: b"fixture",
        sysroot: &root,
        host: "example",
        linker: Linker {
            cc: &rustc,
            version: b"linker",
            ld: None,
        },
        sdk: None,
        codegen: Codegen {
            edition: "2024",
            flags: &[],
            lints: &[],
            binary: &[],
        },
        runtime: &[],
        passed: &[],
    };
    let expected = Inputs::read(&found).unwrap();
    let target = target_identity(found.host, &root).unwrap();
    let mut held: Vec<_> = (0..16).map_while(|_| fs::File::open(&rustc).ok()).collect();
    assert!(held.len() >= 3);
    assert!(fs::File::open(&rustc).is_err());
    drop(held.pop().unwrap());
    let actual = Inputs::read(&found);
    let constrained = target_identity(found.host, &root);
    drop(held);
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(actual.unwrap(), expected);
    assert_eq!(constrained.unwrap(), target);
}
