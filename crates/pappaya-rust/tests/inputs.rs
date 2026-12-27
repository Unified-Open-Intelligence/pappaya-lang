#![cfg(unix)]

use pappaya_rust::build::BuildError;
use pappaya_rust::inputs::{Codegen, Found, Inputs, Linker, target_identity};
use std::fs;
use std::sync::Barrier;
use std::thread;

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
    let root = root.canonicalize().unwrap();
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
    let limit = fs::File::open(&rustc).unwrap_err().to_string();
    let refused = |error: BuildError| {
        assert_eq!(error.exit_status(), 74, "{error}");
        assert!(
            error.path().is_some_and(|p| p.starts_with(&root)),
            "{error}"
        );
        assert!(error.to_string().contains(&limit), "{error}");
    };
    thread::scope(|scope| {
        scope.spawn(|| {
            refused(Inputs::read(&found).unwrap_err());
            refused(target_identity(found.host, &root).unwrap_err());
        });
    });
    for spare in 1..=3 {
        drop(held.pop().unwrap());
        if spare == 1 {
            assert_eq!(Inputs::read(&found).unwrap(), expected);
            assert_eq!(target_identity(found.host, &root).unwrap(), target);
        }
        let start = Barrier::new(2);
        let (manifest, identity) = thread::scope(|scope| {
            let other = scope.spawn(|| {
                start.wait();
                target_identity(found.host, &root)
            });
            start.wait();
            (Inputs::read(&found), other.join().unwrap())
        });
        match manifest {
            Ok(value) => assert_eq!(value, expected),
            Err(error) => refused(error),
        }
        match identity {
            Ok(value) => assert_eq!(value, target),
            Err(error) => refused(error),
        }
    }
    drop(held);
    assert_eq!(Inputs::read(&found).unwrap(), expected);
    assert_eq!(target_identity(found.host, &root).unwrap(), target);
    fs::remove_dir_all(&root).unwrap();
}
