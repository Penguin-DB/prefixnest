use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};

fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_prefixnest"))
        .arg("--data-dir")
        .arg(root.join("data"))
        .arg("--config")
        .arg(root.join("config.json"))
        .args(args)
        .output()
        .unwrap()
}

fn ok(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn script(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn generate_shell_completions_and_man_page_without_data_directory() {
    let temp = tempfile::tempdir().unwrap();
    let completions = run(temp.path(), &["generate", "completions", "bash"]);
    assert!(
        completions.status.success(),
        "{}",
        String::from_utf8_lossy(&completions.stderr)
    );
    let completions = String::from_utf8(completions.stdout).unwrap();
    assert!(completions.contains("prefixnest"));
    assert!(completions.contains("generate"));
    assert!(completions.contains("quickstart"));

    let man = run(temp.path(), &["generate", "man"]);
    assert!(
        man.status.success(),
        "{}",
        String::from_utf8_lossy(&man.stderr)
    );
    let man = String::from_utf8(man.stdout).unwrap();
    assert!(man.contains(".TH prefixnest 1"));
    assert!(man.contains("Generate shell completions or a man page"));
    assert!(!temp.path().join("data").exists());
}

#[test]
fn version_and_upgrade_confirmation_do_not_initialize_data_directory() {
    let temp = tempfile::tempdir().unwrap();
    let version = ok(run(temp.path(), &["version"]));
    assert_eq!(version["version"], env!("CARGO_PKG_VERSION"));
    let upgrade = run(temp.path(), &["upgrade", "--method", "binary"]);
    assert!(!upgrade.status.success());
    assert!(String::from_utf8_lossy(&upgrade.stderr).contains("--yes"));
    assert!(!temp.path().join("data").exists());
}

#[test]
fn desktop_install_creates_an_opt_in_entry_without_overwriting() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    script(&bin.join("update-desktop-database"), "#!/bin/sh\nexit 0\n");
    let output = Command::new(env!("CARGO_BIN_EXE_prefixnest"))
        .arg("--data-dir")
        .arg(root.join("data"))
        .arg("desktop")
        .arg("install")
        .env("XDG_DATA_HOME", root.join("xdg"))
        .env("PATH", &bin)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let entry = root.join("xdg/applications/prefixnest.desktop");
    let contents = fs::read_to_string(&entry).unwrap();
    assert!(contents.contains("desktop open -- %f"));
    assert!(contents.contains("application/x-msi;"));
    let output = Command::new(env!("CARGO_BIN_EXE_prefixnest"))
        .arg("--data-dir")
        .arg(root.join("data"))
        .arg("desktop")
        .arg("install")
        .env("XDG_DATA_HOME", root.join("xdg"))
        .env("PATH", &bin)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(fs::read_to_string(entry).unwrap(), contents);
}

#[test]
fn doctor_reports_failed_prerequisites_as_json_and_returns_failure() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    script(
        &bin.join("cp"),
        "#!/bin/sh\necho 'reflinks unavailable' >&2\nexit 1\n",
    );
    fs::write(
        root.join("config.json"),
        serde_json::to_vec(&json!({"sources": {
            "system-wine": {"kind": "wine", "path": root.join("missing-wine")},
            "downloaded-wine": {
                "kind": "wine",
                "url": "https://example.org/wine.tar.gz",
                "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
            }
        }}))
        .unwrap(),
    )
    .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_prefixnest"))
        .arg("--data-dir")
        .arg(root.join("data"))
        .arg("--config")
        .arg(root.join("config.json"))
        .arg("doctor")
        .env("PATH", &bin)
        .output()
        .unwrap();

    assert!(!output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["status"], "error");
    let checks = report["checks"].as_array().unwrap();
    assert!(checks.iter().any(|check| {
        check["name"] == "data-directory-reflinks"
            && check["status"] == "error"
            && check["message"]
                .as_str()
                .unwrap()
                .contains("reflinks unavailable")
    }));
    assert!(checks
        .iter()
        .any(|check| { check["name"] == "source:system-wine" && check["status"] == "error" }));
    assert!(checks.iter().any(|check| {
        check["name"] == "source:downloaded-wine" && check["status"] == "warning"
    }));
    assert!(fs::read_dir(root.join("data/sources"))
        .unwrap()
        .next()
        .is_none());
}

#[test]
fn wine_base_and_prefix_lifecycle() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    script(
        &bin.join("wine"),
        "#!/bin/sh\nmkdir -p \"$WINEPREFIX/drive_c\"\nprintf original > \"$WINEPREFIX/system.reg\"\necho runner-output\n",
    );
    script(&bin.join("wineserver"), "#!/bin/sh\nexit 0\n");
    fs::write(
        root.join("config.json"),
        serde_json::to_vec(&json!({"sources": {
            "wine": {"kind": "wine", "path": bin.join("wine")}
        }}))
        .unwrap(),
    )
    .unwrap();

    let base = ok(run(root, &["base", "create", "base1", "--source", "wine"]));
    assert_eq!(base["kind"], "wine");
    assert_eq!(base["source"], "wine");
    assert_eq!(
        ok(run(root, &["base", "list"])).as_array().unwrap().len(),
        1
    );
    assert!(!run(root, &["base", "create", "base1", "--source", "wine"])
        .status
        .success());

    let probe = root.join("probe");
    let supported = Command::new("cp")
        .args(["--reflink=always", "--"])
        .arg(root.join("data/bases/base1/data/system.reg"))
        .arg(&probe)
        .status()
        .unwrap()
        .success();
    if !supported {
        assert!(
            !run(root, &["prefix", "create", "game1", "--base", "base1"])
                .status
                .success()
        );
        assert!(!root.join("data/prefixes/game1").exists());
        assert!(root.join("data/bases/base1/base.json").exists());
        eprintln!("Skipping prefix lifecycle: temporary filesystem does not support reflinks");
        return;
    }

    script(&bin.join("wineserver"), "#!/bin/sh\nexec sleep 10\n");
    assert!(
        !run(root, &["prefix", "create", "game1", "--base", "base1"])
            .status
            .success()
    );
    assert!(!root.join("data/prefixes/game1").exists());
    script(&bin.join("wineserver"), "#!/bin/sh\nexit 0\n");
    let prefix = ok(run(root, &["prefix", "create", "game1", "--base", "base1"]));
    let prefix_path = Path::new(prefix["path"].as_str().unwrap());
    fs::write(prefix_path.join("system.reg"), "changed").unwrap();
    assert_eq!(
        fs::read_to_string(root.join("data/bases/base1/data/system.reg")).unwrap(),
        "original"
    );
    assert_eq!(
        ok(run(root, &["prefix", "list"])).as_array().unwrap().len(),
        1
    );
    assert!(!run(root, &["base", "remove", "base1", "--yes"])
        .status
        .success());
    script(&bin.join("wineserver"), "#!/bin/sh\nexec sleep 10\n");
    assert!(!run(root, &["prefix", "remove", "game1", "--yes"])
        .status
        .success());
    assert!(prefix_path.join("system.reg").exists());
    script(&bin.join("wineserver"), "#!/bin/sh\nexit 0\n");
    assert!(!run(root, &["prefix", "remove", "game1"]).status.success());
    ok(run(root, &["prefix", "remove", "game1", "--yes"]));
    ok(run(root, &["base", "remove", "base1", "--yes"]));
}

#[test]
fn imported_base_rejects_external_drive_symlink() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let base = root.join("input");
    fs::create_dir(&base).unwrap();
    std::os::unix::fs::symlink(root, base.join("drive_c")).unwrap();
    fs::write(base.join("system.reg"), "registry").unwrap();
    fs::write(
        root.join("config.json"),
        serde_json::to_vec(&json!({"sources": {
            "wine": {"kind": "wine", "path": "/bin/true"},
            "base": {"kind": "wine-base", "path": base, "runner": "wine"}
        }}))
        .unwrap(),
    )
    .unwrap();
    assert!(!run(root, &["base", "create", "bad", "--source", "base"])
        .status
        .success());
    assert!(!root.join("data/bases/bad").exists());
    fs::remove_file(base.join("drive_c")).unwrap();
    fs::create_dir(base.join("drive_c")).unwrap();
    std::os::unix::fs::symlink(root.join("outside-registry"), base.join("user.reg")).unwrap();
    assert!(!run(root, &["base", "create", "bad", "--source", "base"])
        .status
        .success());
    assert!(!root.join("data/bases/bad").exists());
}

#[test]
fn imports_prepared_base_with_its_declared_runner() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let bin = root.join("bin");
    let source = root.join("input");
    fs::create_dir(&bin).unwrap();
    fs::create_dir(&source).unwrap();
    fs::create_dir(source.join("drive_c")).unwrap();
    fs::write(source.join("system.reg"), "imported registry").unwrap();
    script(&bin.join("wine"), "#!/bin/sh\nexit 1\n");
    script(&bin.join("wineserver"), "#!/bin/sh\nexit 0\n");
    fs::write(
        root.join("config.json"),
        serde_json::to_vec(&json!({"sources": {
            "wine": {"kind": "wine", "path": bin.join("wine")},
            "base": {"kind": "wine-base", "path": source, "runner": "wine"},
            "wrong": {"kind": "proton-base", "path": source, "runner": "wine"}
        }}))
        .unwrap(),
    )
    .unwrap();
    let created = ok(run(root, &["base", "create", "base1", "--source", "base"]));
    assert_eq!(created["kind"], "wine");
    assert_eq!(created["source"], "base");
    assert_eq!(created["runner_source"], "wine");
    assert_eq!(
        fs::read_to_string(root.join("data/bases/base1/data/system.reg")).unwrap(),
        "imported registry"
    );
    assert!(!run(root, &["base", "create", "bad", "--source", "wrong"])
        .status
        .success());
    assert!(!root.join("data/bases/bad").exists());
}

#[test]
fn timeout_retains_incomplete_base_and_reports_log() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    script(
        &bin.join("wine"),
        "#!/bin/sh\necho runner-started\nexec sleep 10\n",
    );
    fs::write(
        root.join("config.json"),
        serde_json::to_vec(&json!({
            "initialization_timeout_seconds": 1,
            "sources": {"wine": {"kind": "wine", "path": bin.join("wine")}}
        }))
        .unwrap(),
    )
    .unwrap();
    let output = run(root, &["base", "create", "base1", "--source", "wine"]);
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("timed out") && error.contains("incomplete base retained"));
    let base = root.join("data/bases/base1");
    assert!(base.is_dir());
    assert!(!base.join("base.json").exists());
    assert!(fs::read_to_string(base.join("runner.log"))
        .unwrap()
        .contains("runner-started"));
}

#[test]
fn external_prefixes_are_retained_by_default_and_delete_only_the_original() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    script(
        &bin.join("wine"),
        "#!/bin/sh\nmkdir -p \"$WINEPREFIX/drive_c\"\nprintf original > \"$WINEPREFIX/system.reg\"\n",
    );
    script(&bin.join("wineserver"), "#!/bin/sh\nexit 0\n");
    fs::write(
        root.join("config.json"),
        serde_json::to_vec(&json!({"sources": {
            "wine": {"kind": "wine", "path": bin.join("wine")}
        }}))
        .unwrap(),
    )
    .unwrap();
    ok(run(root, &["base", "create", "base", "--source", "wine"]));
    let existing = root.join("existing");
    fs::create_dir(&existing).unwrap();
    fs::write(existing.join("keep"), "keep").unwrap();
    let existing_path = existing.to_str().unwrap();
    assert!(!run(
        root,
        &[
            "prefix",
            "create",
            "bad",
            "--base",
            "base",
            "--path",
            existing_path
        ]
    )
    .status
    .success());
    assert_eq!(fs::read_to_string(existing.join("keep")).unwrap(), "keep");
    let link = root.join("link");
    std::os::unix::fs::symlink(&existing, &link).unwrap();
    assert!(!run(
        root,
        &[
            "prefix",
            "create",
            "linked",
            "--base",
            "base",
            "--path",
            link.to_str().unwrap()
        ]
    )
    .status
    .success());
    assert_eq!(fs::read_to_string(existing.join("keep")).unwrap(), "keep");
    let target = root.join("game");
    let target_path = target.to_str().unwrap();
    let created = run(
        root,
        &[
            "prefix",
            "create",
            "game",
            "--base",
            "base",
            "--path",
            target_path,
        ],
    );
    if !created.status.success() {
        let probe = root.join("probe");
        let supported = Command::new("cp")
            .args(["--reflink=always", "--"])
            .arg(root.join("data/bases/base/data/system.reg"))
            .arg(probe)
            .status()
            .unwrap()
            .success();
        assert!(!supported, "{}", String::from_utf8_lossy(&created.stderr));
        assert!(!target.exists());
        return;
    }
    let prefix = ok(created);
    assert_eq!(prefix["path"], target_path);
    fs::write(target.join("save"), "save").unwrap();
    let removed = ok(run(root, &["prefix", "remove", "game", "--yes"]));
    assert_eq!(removed["files_deleted"], false);
    assert_eq!(fs::read_to_string(target.join("save")).unwrap(), "save");
    assert!(!root.join("data/prefixes/game").exists());

    let second = root.join("second");
    let second_path = second.to_str().unwrap();
    ok(run(
        root,
        &[
            "prefix",
            "create",
            "second",
            "--base",
            "base",
            "--path",
            second_path,
        ],
    ));
    let moved = root.join("original-second");
    fs::rename(&second, &moved).unwrap();
    fs::create_dir(&second).unwrap();
    fs::write(second.join("keep"), "replacement").unwrap();
    assert!(!run(
        root,
        &["prefix", "remove", "second", "--yes", "--delete-files"]
    )
    .status
    .success());
    assert_eq!(
        fs::read_to_string(second.join("keep")).unwrap(),
        "replacement"
    );
    ok(run(root, &["prefix", "remove", "second", "--yes"]));
    assert!(moved.join("system.reg").exists());

    let third = root.join("third");
    ok(run(
        root,
        &[
            "prefix",
            "create",
            "third",
            "--base",
            "base",
            "--path",
            third.to_str().unwrap(),
        ],
    ));
    fs::write(third.join("save"), "save").unwrap();
    assert!(!run(root, &["prefix", "remove", "third", "--delete-files"])
        .status
        .success());
    let deleted = ok(run(
        root,
        &["prefix", "remove", "third", "--yes", "--delete-files"],
    ));
    assert_eq!(deleted["files_deleted"], true);
    assert!(!third.exists());
    assert!(target.join("save").exists());
}

#[test]
fn external_proton_path_contains_compatibility_data() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let bin = root.join("bin");
    let steam = root.join("steam");
    fs::create_dir(&bin).unwrap();
    fs::create_dir_all(bin.join("files/bin")).unwrap();
    fs::create_dir(&steam).unwrap();
    script(
        &bin.join("proton"),
        "#!/bin/sh\nmkdir -p \"$STEAM_COMPAT_DATA_PATH/pfx/drive_c\"\nprintf original > \"$STEAM_COMPAT_DATA_PATH/pfx/system.reg\"\nprintf metadata > \"$STEAM_COMPAT_DATA_PATH/version\"\n",
    );
    script(&bin.join("files/bin/wineserver"), "#!/bin/sh\nexit 0\n");
    fs::write(
        root.join("config.json"),
        serde_json::to_vec(&json!({"sources": {
            "proton": {"kind": "proton", "path": bin.join("proton"), "steam_path": steam}
        }}))
        .unwrap(),
    )
    .unwrap();
    ok(run(root, &["base", "create", "base", "--source", "proton"]));
    let target = root.join("compat");
    let created = run(
        root,
        &[
            "prefix",
            "create",
            "game",
            "--base",
            "base",
            "--path",
            target.to_str().unwrap(),
        ],
    );
    if !created.status.success() {
        let supported = Command::new("cp")
            .args(["--reflink=always", "--"])
            .arg(root.join("data/bases/base/data/pfx/system.reg"))
            .arg(root.join("probe"))
            .status()
            .unwrap()
            .success();
        assert!(!supported, "{}", String::from_utf8_lossy(&created.stderr));
        assert!(!target.exists());
        return;
    }
    let prefix = ok(created);
    assert_eq!(prefix["path"], target.join("pfx").to_str().unwrap());
    assert_eq!(
        fs::read_to_string(target.join("version")).unwrap(),
        "metadata"
    );
    ok(run(root, &["prefix", "remove", "game", "--yes"]));
    assert!(target.join("pfx/system.reg").exists());
}
