use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn command(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_prefixnest"));
    command.arg("--data-dir").arg(root.join("data"));
    command.arg("--config").arg(root.join("config.json"));
    command
}

fn run(root: &Path, args: &[&str]) -> Output {
    command(root).args(args).output().unwrap()
}

#[test]
fn manages_sources_and_preserves_dependent_entries() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    assert!(run(
        root,
        &[
            "source",
            "add",
            "wine",
            "--kind",
            "wine",
            "--path",
            "/usr/bin/wine"
        ]
    )
    .status
    .success());
    assert!(run(
        root,
        &[
            "source",
            "add",
            "base",
            "--kind",
            "wine-base",
            "--path",
            "/some/base",
            "--runner",
            "wine"
        ]
    )
    .status
    .success());
    let list = run(root, &["source", "list"]);
    assert!(list.status.success());
    let sources: Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(sources["base"]["runner"], "wine");
    let original = fs::read(root.join("config.json")).unwrap();
    assert!(!run(root, &["source", "remove", "wine"]).status.success());
    assert!(!run(
        root,
        &["source", "add", "wine", "--kind", "wine", "--path", "/other"]
    )
    .status
    .success());
    assert!(!run(
        root,
        &[
            "source",
            "add",
            "bad",
            "--kind",
            "wine",
            "--url",
            "https://example.org/a.tar.gz",
            "--sha256",
            "bad"
        ]
    )
    .status
    .success());
    assert_eq!(fs::read(root.join("config.json")).unwrap(), original);
    assert!(run(root, &["source", "remove", "base"]).status.success());
    assert!(run(root, &["source", "remove", "wine"]).status.success());
    assert!(!run(root, &["source", "remove", "missing"]).status.success());
}

#[test]
fn rejects_unknown_config_fields_without_rewriting() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let content = br#"{"sources":{},"unknown":"keep"}"#;
    fs::write(root.join("config.json"), content).unwrap();
    assert!(!run(
        root,
        &[
            "source",
            "add",
            "wine",
            "--kind",
            "wine",
            "--path",
            "/usr/bin/wine"
        ]
    )
    .status
    .success());
    assert_eq!(fs::read(root.join("config.json")).unwrap(), content);
}

#[test]
fn concurrent_edits_from_distinct_data_roots_are_not_lost() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut one = command(root);
    one.args([
        "source",
        "add",
        "one",
        "--kind",
        "wine",
        "--path",
        "/usr/bin/wine",
    ]);
    let mut two = Command::new(env!("CARGO_BIN_EXE_prefixnest"));
    two.arg("--data-dir")
        .arg(root.join("other-data"))
        .arg("--config")
        .arg(root.join("config.json"))
        .args([
            "source",
            "add",
            "two",
            "--kind",
            "wine",
            "--path",
            "/usr/bin/wine",
        ]);
    let first = one.spawn().unwrap();
    let second = two.spawn().unwrap();
    assert!(first.wait_with_output().unwrap().status.success());
    assert!(second.wait_with_output().unwrap().status.success());
    let config: Value =
        serde_json::from_slice(&fs::read(root.join("config.json")).unwrap()).unwrap();
    assert!(config["sources"]["one"].is_object());
    assert!(config["sources"]["two"].is_object());
}

#[test]
#[ignore = "requires GitHub API access"]
fn catalog_lists_and_registers_a_pinned_release() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let listing = run(root, &["catalog", "list", "ge-proton"]);
    assert!(
        listing.status.success(),
        "{}",
        String::from_utf8_lossy(&listing.stderr)
    );
    let releases: Value = serde_json::from_slice(&listing.stdout).unwrap();
    let (tag, asset) = releases
        .as_array()
        .unwrap()
        .iter()
        .find_map(|release| {
            let tag = release["tag"].as_str()?;
            let asset = release["assets"]
                .as_array()?
                .iter()
                .find(|asset| asset["sha256"].is_string())?;
            Some((tag, asset))
        })
        .expect("no catalog asset with SHA-256");
    let name = asset["name"].as_str().unwrap();
    let output = run(
        root,
        &[
            "catalog",
            "add",
            "ge",
            "--family",
            "ge-proton",
            "--tag",
            tag,
            "--asset",
            name,
            "--subpath",
            "proton",
            "--steam-path",
            "/steam",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let config: Value =
        serde_json::from_slice(&fs::read(root.join("config.json")).unwrap()).unwrap();
    assert_eq!(config["sources"]["ge"]["sha256"], asset["sha256"]);
    assert_eq!(config["sources"]["ge"]["url"], asset["url"]);
}
