use regex::Regex;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RUNTIME: &str = "pappaya-rt";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    fs::read_to_string(repo_root().join(relative))
        .unwrap_or_else(|e| panic!("cannot read {relative}: {e}"))
}

fn read_toml(relative: &str) -> toml::Table {
    read(relative)
        .parse()
        .unwrap_or_else(|e| panic!("{relative} is not TOML: {e}"))
}

fn text<'a>(table: &'a toml::Value, key: &str, relative: &str) -> &'a str {
    table
        .get(key)
        .and_then(toml::Value::as_str)
        .unwrap_or_else(|| panic!("{relative}: a [[package]] entry has no {key}: {table:?}"))
}

fn is_pre_release(version: &str) -> bool {
    version
        .split_once('+')
        .map_or(version, |(release, _)| release)
        .contains('-')
}

fn pre_releases(relative: &str) -> Vec<String> {
    let lockfile = read_toml(relative);
    let packages = lockfile
        .get("package")
        .and_then(toml::Value::as_array)
        .unwrap_or_else(|| panic!("{relative} has no [[package]] entry"));
    packages
        .iter()
        .map(|package| {
            (
                text(package, "name", relative),
                text(package, "version", relative),
            )
        })
        .filter(|(_, version)| is_pre_release(version))
        .map(|(name, version)| format!("{name} {version}"))
        .collect()
}

#[test]
fn no_locked_package_is_a_pre_release() {
    assert_eq!(pre_releases("Cargo.lock"), Vec::<String>::new());
}

#[test]
fn the_pre_release_fixture_names_its_one_pre_release() {
    assert_eq!(
        pre_releases("ci/fixtures/pre-release.lock"),
        ["clap 4.0.0-rc.1"]
    );
}

#[test]
fn every_valid_formatting_of_a_package_entry_is_read() {
    assert_eq!(
        pre_releases("ci/fixtures/formatting.lock"),
        [
            "version-first 0.1.0-alpha.1",
            "no-spaces 0.2.0-beta.2",
            "indented 0.3.0-rc.3",
            "literal 0.4.0-pre.4",
        ]
    );
}

#[test]
fn only_a_hyphen_before_build_metadata_marks_a_pre_release() {
    for (version, pre_release) in [
        ("1.0.0", false),
        ("1.0.0+build-7", false),
        ("1.0.0-rc.1", true),
        ("1.0.0-alpha+build", true),
        ("0.0.0-0", true),
    ] {
        assert_eq!(is_pre_release(version), pre_release, "{version}");
    }
}

struct Dependencies {
    production: Vec<String>,
    development: Vec<String>,
}

fn dependencies_of(manifest: &Path, package: &str) -> Dependencies {
    let output = Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--offline",
            "--no-deps",
            "--format-version",
            "1",
            "--manifest-path",
        ])
        .arg(manifest)
        .output()
        .expect("cargo starts");
    assert!(
        output.status.success(),
        "cargo metadata failed on {}:\n{}",
        manifest.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("cargo metadata prints JSON");
    let found = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|entry| entry["name"] == package)
        .unwrap_or_else(|| panic!("{} has no package {package}", manifest.display()));
    let mut dependencies = Dependencies {
        production: Vec::new(),
        development: Vec::new(),
    };
    for dependency in found["dependencies"].as_array().into_iter().flatten() {
        let name = dependency["name"].as_str().expect("a dependency name");
        let described = match (dependency["kind"].as_str(), dependency["target"].as_str()) {
            (kind, Some(target)) => format!("{name} ({}, {target})", kind.unwrap_or("normal")),
            (kind, None) => format!("{name} ({})", kind.unwrap_or("normal")),
        };
        if dependency["kind"] == "dev" {
            dependencies.development.push(described);
        } else {
            dependencies.production.push(described);
        }
    }
    dependencies
}

fn assert_runtime_depends_on_nothing(manifest: &str) {
    let production = dependencies_of(&repo_root().join(manifest), RUNTIME).production;
    assert!(
        production.is_empty(),
        "{manifest}: {RUNTIME} ships inside every built program, so it may not gain a production dependency: {production:?}"
    );
}

#[test]
fn the_runtime_has_no_production_dependency() {
    assert_runtime_depends_on_nothing("crates/pappaya-rt/Cargo.toml");
}

#[test]
fn dev_dependencies_are_counted_apart_from_production_ones() {
    let fixture = dependencies_of(
        &repo_root().join("ci/fixtures/runtime-dependency/Cargo.toml"),
        RUNTIME,
    );
    assert_eq!(fixture.production, ["libc (normal, cfg(unix))"]);
    assert_eq!(fixture.development, ["regex (dev)"]);
}

fn pins_section() -> String {
    let readme = read("ci/README.md");
    let (_, after) = readme
        .split_once("\n## Pins\n")
        .expect("ci/README.md has a Pins section");
    after
        .split_once("\n## ")
        .map_or(after, |(section, _)| section)
        .to_string()
}

fn pins_table(section: &str) -> BTreeMap<String, String> {
    section
        .lines()
        .filter(|line| line.starts_with("| "))
        .skip(2)
        .map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            assert_eq!(
                cells.len(),
                6,
                "a Pins row with other than four cells: {line}"
            );
            (cells[1].to_string(), cells[3].to_string())
        })
        .collect()
}

fn exact_cargo_pins() -> Vec<(String, String)> {
    let crates = repo_root().join("crates");
    let mut manifests = vec![repo_root().join("Cargo.toml")];
    manifests.extend(
        fs::read_dir(&crates)
            .expect("a readable crates folder")
            .map(|entry| entry.expect("a crates entry").path().join("Cargo.toml"))
            .filter(|manifest| manifest.is_file()),
    );
    manifests
        .iter()
        .flat_map(|manifest| {
            fs::read_to_string(manifest)
                .expect("a readable manifest")
                .lines()
                .filter_map(|line| {
                    let (name, value) = line.split_once(" = ")?;
                    let version = value.split("\"=").nth(1)?.split('"').next()?;
                    Some((name.trim().to_string(), version.to_string()))
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn workflows() -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(repo_root().join(".github/workflows"))
        .expect("a readable workflows folder")
        .map(|entry| {
            entry
                .expect("a workflows entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.ends_with(".yml") || name.ends_with(".yaml"))
        .map(|name| format!(".github/workflows/{name}"))
        .collect();
    found.sort();
    assert!(!found.is_empty(), "no workflow was read");
    found
}

fn workflow_actions(text: &str) -> Result<Vec<String>, Vec<String>> {
    let key = Regex::new(r#"(^|[^A-Za-z0-9_-])uses["']?\s*:"#).expect("the uses key pattern");
    let line_form =
        Regex::new(r#"^\s*(-\s+)?uses:\s+([^\s"'{}#,]+)\s*$"#).expect("the uses line pattern");
    let action = Regex::new(r"^([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)(/[^@]*)?@([^@]+)$")
        .expect("the action pattern");
    let mut actions = Vec::new();
    let mut unread = Vec::new();
    for (number, line) in text.lines().enumerate() {
        if !key.is_match(line) {
            continue;
        }
        match line_form.captures(line).map(|found| found[2].to_string()) {
            Some(used) if used.starts_with("./") || used.starts_with("docker://") => {}
            Some(used) if action.is_match(&used) => actions.push(used),
            _ => unread.push(format!("{}: {line}", number + 1)),
        }
    }
    if unread.is_empty() {
        Ok(actions)
    } else {
        Err(unread)
    }
}

fn code(value: &str) -> String {
    format!("`{value}`")
}

#[test]
fn the_pins_section_names_every_exact_pin_with_its_value() {
    let section = pins_section();
    let channel = read_toml("rust-toolchain.toml")["toolchain"]["channel"]
        .as_str()
        .expect("rust-toolchain.toml names a channel")
        .to_string();
    let containerfile = read("ci/Containerfile");
    let image = containerfile
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("FROM "))
        .expect("the Containerfile starts FROM an image");
    let snapshot = containerfile
        .lines()
        .find_map(|line| line.strip_prefix("ARG DEBIAN_SNAPSHOT="))
        .expect("the Containerfile names a Debian snapshot");
    let osv = read("ci/osv-scanner.txt");
    let mut osv_lines = osv.lines();
    let release = osv_lines
        .next()
        .expect("ci/osv-scanner.txt names a release");
    let mut expected = BTreeMap::from([
        ("Rust".to_string(), code(&channel)),
        ("osv-scanner".to_string(), code(release)),
        ("Gate image".to_string(), code(image)),
        ("Debian snapshot".to_string(), code(snapshot)),
    ]);
    for line in osv_lines {
        let (sum, asset) = line
            .split_once("  ")
            .unwrap_or_else(|| panic!("ci/osv-scanner.txt: no SUM  FILE line: {line}"));
        expected.insert(code(asset), code(sum));
    }
    let cargo_pins = exact_cargo_pins();
    assert!(!cargo_pins.is_empty(), "no exact Cargo pin was read");
    for (name, version) in cargo_pins {
        expected.insert(code(&name), code(&format!("={version}")));
    }
    for workflow in workflows() {
        let actions = workflow_actions(&read(&workflow))
            .unwrap_or_else(|unread| panic!("{workflow} hides actions in {unread:?}"));
        for action in &actions {
            let (name, _) = action
                .split_once('@')
                .unwrap_or_else(|| panic!("{workflow} uses {action} with no @"));
            if let Some(other) = expected.insert(code(name), code(action)) {
                assert_eq!(
                    other,
                    code(action),
                    "{workflow} pins {name} unlike another workflow"
                );
            }
        }
    }
    assert_eq!(pins_table(&section), expected);
    for rule in ["newest stable", "never a pre-release", "pull request"] {
        assert!(
            section.contains(rule),
            "the Pins section does not say {rule:?}"
        );
    }
}

#[test]
fn the_forms_that_hide_an_action_are_refused() {
    assert_eq!(
        workflow_actions(&read("ci/fixtures/freshness/hidden-actions.yaml")),
        Err(vec![
            "11:       - { uses: actions/checkout@v7.0.0 }".to_string(),
            "15:       - \"uses\": actions/checkout@v7.0.0".to_string(),
        ])
    );
    assert_eq!(
        workflow_actions(
            "    steps:\n      - uses: actions/checkout@v7.0.1\n      - uses: ./local\n"
        ),
        Ok(vec!["actions/checkout@v7.0.1".to_string()])
    );
}
