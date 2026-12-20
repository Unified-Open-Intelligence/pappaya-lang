use std::collections::BTreeSet;
use std::process::Command;

use serde_json::{Value, json};

fn workspace() -> Value {
    let out = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "metadata",
            "--no-deps",
            "--offline",
            "--format-version",
            "1",
        ])
        .output()
        .expect("cargo metadata runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("cargo metadata prints JSON")
}

fn packages(metadata: &Value) -> &[Value] {
    metadata["packages"].as_array().map_or(&[], Vec::as_slice)
}

fn built_with<'m>(metadata: &'m Value, package: &str) -> impl Iterator<Item = &'m str> {
    packages(metadata)
        .iter()
        .filter(move |candidate| candidate["name"] == package)
        .flat_map(|found| found["dependencies"].as_array().into_iter().flatten())
        .filter(|dependency| dependency["kind"] != "dev")
        .filter_map(|dependency| dependency["name"].as_str())
}

fn reached(metadata: &Value, from: &str) -> BTreeSet<String> {
    let members: BTreeSet<&str> = packages(metadata)
        .iter()
        .filter_map(|package| package["name"].as_str())
        .collect();
    let mut seen = BTreeSet::new();
    let mut pending = vec![from.to_string()];
    while let Some(package) = pending.pop() {
        for dependency in built_with(metadata, &package) {
            if members.contains(dependency) && seen.insert(dependency.to_string()) {
                pending.push(dependency.to_string());
            }
        }
    }
    seen
}

fn depends_directly(metadata: &Value, from: &str, on: &str) -> bool {
    packages(metadata)
        .iter()
        .filter(|candidate| candidate["name"] == from)
        .flat_map(|found| found["dependencies"].as_array().into_iter().flatten())
        .any(|dependency| {
            dependency["name"] == on
                && dependency["kind"].is_null()
                && dependency["optional"] == false
                && dependency["target"].is_null()
        })
}

#[test]
fn the_interpreter_runs_a_resolved_program_without_the_checker() {
    let metadata = workspace();
    assert!(depends_directly(
        &metadata,
        "pappaya-interp",
        "pappaya-resolved"
    ));
    let names = reached(&metadata, "pappaya-interp");
    assert!(!names.contains("pappaya-check"), "{names:?}");
}

#[test]
fn only_a_plain_dependency_named_in_the_manifest_is_direct() {
    let dependency = |name: &str, kind: Value, optional: bool, target: Value| json!({ "name": name, "kind": kind, "optional": optional, "target": target });
    let package = |name: &str, dependencies: Vec<Value>| json!({ "name": name, "dependencies": dependencies });
    let metadata = json!({ "packages": [
        package("top", vec![
            dependency("plain", Value::Null, false, Value::Null),
            dependency("built", json!("build"), false, Value::Null),
            dependency("tested", json!("dev"), false, Value::Null),
            dependency("optional", Value::Null, true, Value::Null),
            dependency("windows", Value::Null, false, json!("cfg(windows)")),
            dependency("middle", Value::Null, false, Value::Null),
        ]),
        package("middle", vec![dependency("deeper", Value::Null, false, Value::Null)]),
    ]});
    let direct = |on: &str| depends_directly(&metadata, "top", on);
    assert!(direct("plain"));
    for not_direct in ["built", "tested", "optional", "windows", "deeper"] {
        assert!(!direct(not_direct), "{not_direct}");
    }
}

#[test]
fn every_kind_of_dependency_but_a_dev_one_is_followed() {
    let dependency = |name: &str, kind: Value, optional: bool, target: Value| json!({ "name": name, "kind": kind, "optional": optional, "target": target });
    let package = |name: &str, dependencies: Vec<Value>| json!({ "name": name, "dependencies": dependencies });
    let metadata = json!({ "packages": [
        package("top", vec![
            dependency("built", json!("build"), false, Value::Null),
            dependency("optional", Value::Null, true, Value::Null),
            dependency("windows", Value::Null, false, json!("cfg(windows)")),
            dependency("tested", json!("dev"), false, Value::Null),
            dependency("serde", Value::Null, false, Value::Null),
        ]),
        package("built", vec![]),
        package("optional", vec![dependency("deeper", Value::Null, false, Value::Null)]),
        package("windows", vec![]),
        package("deeper", vec![]),
        package("tested", vec![]),
    ]});
    assert_eq!(
        reached(&metadata, "top"),
        ["built", "deeper", "optional", "windows"]
            .map(String::from)
            .into()
    );
}
