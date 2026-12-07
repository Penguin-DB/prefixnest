use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::process::Command;

fn exercise(kind: &str, runner: &str, steam: Option<&str>) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let data = root.join("data");
    let runner_path = if kind == "proton" {
        let original = fs::canonicalize(runner).unwrap();
        let copy = root.join("runner");
        fs::create_dir(&copy).unwrap();
        assert!(Command::new("cp")
            .args(["-a", "--reflink=always", "--"])
            .arg(original.parent().unwrap().join("."))
            .arg(&copy)
            .status()
            .unwrap()
            .success());
        copy.join("proton")
    } else {
        fs::canonicalize(runner).unwrap()
    };
    let steam_path = if let Some(steam) = steam {
        let copy = root.join("steam");
        fs::create_dir(&copy).unwrap();
        let legacy = Path::new(steam).join("legacycompat");
        if legacy.is_dir() {
            assert!(Command::new("cp")
                .args(["-a", "--reflink=always", "--"])
                .arg(legacy)
                .arg(&copy)
                .status()
                .unwrap()
                .success());
        }
        Some(copy)
    } else {
        None
    };
    let config = root.join("config.json");
    let mut source = json!({"kind": kind, "path": runner_path});
    if let Some(steam) = &steam_path {
        source["steam_path"] = json!(steam);
    }
    fs::write(
        &config,
        serde_json::to_vec(&json!({
            "initialization_timeout_seconds": 180,
            "sources": {"test": source}
        }))
        .unwrap(),
    )
    .unwrap();

    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_prefixnest"))
            .arg("--data-dir")
            .arg(&data)
            .arg("--config")
            .arg(&config)
            .args(args)
            .env("HOME", &home)
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_CACHE_HOME", home.join(".cache"))
            .env("WINEDEBUG", "-all")
            .env("WINEDLLOVERRIDES", "mscoree,mshtml,winegstreamer=")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .output()
            .unwrap()
    };
    let created = cli(&["base", "create", "base", "--source", "test"]);
    if !created.status.success() {
        let error = String::from_utf8_lossy(&created.stderr);
        let retained = temp.keep();
        panic!(
            "initialization failed; retained {}: {error}",
            retained.display()
        );
    }
    let base_prefix = if kind == "proton" {
        data.join("bases/base/data/pfx")
    } else {
        data.join("bases/base/data")
    };
    let original_registry = fs::read(base_prefix.join("system.reg")).unwrap();
    let external = root.join("external");
    let cloned = cli(&[
        "prefix",
        "create",
        "game",
        "--base",
        "base",
        "--path",
        external.to_str().unwrap(),
    ]);
    assert!(
        cloned.status.success(),
        "{}",
        String::from_utf8_lossy(&cloned.stderr)
    );
    let metadata: Value = serde_json::from_slice(&cloned.stdout).unwrap();
    let prefix = Path::new(metadata["path"].as_str().unwrap());
    assert_eq!(
        prefix,
        if kind == "proton" {
            external.join("pfx")
        } else {
            external.clone()
        }
    );
    assert!(prefix.join("system.reg").is_file());
    let output = cli(&["prefix", "run", "game", "cmd.exe", "--", "/c", "exit", "0"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let server = if kind == "proton" {
        runner_path.parent().unwrap().join("files/bin/wineserver")
    } else {
        runner_path.parent().unwrap().join("wineserver")
    };
    assert!(Command::new(server)
        .arg("-w")
        .env("HOME", &home)
        .env("WINEPREFIX", prefix)
        .status()
        .unwrap()
        .success());
    assert_eq!(
        fs::read(base_prefix.join("system.reg")).unwrap(),
        original_registry
    );
    if kind == "wine" && std::env::var_os("PREFIXNEST_TEST_WINETRICKS").is_some() {
        let before = fs::read(prefix.join("system.reg")).unwrap();
        let installed = cli(&["prefix", "install", "game", "--", "-q", "win7"]);
        assert!(
            installed.status.success(),
            "Winetricks failed: {}",
            String::from_utf8_lossy(&installed.stderr)
        );
        assert_ne!(fs::read(prefix.join("system.reg")).unwrap(), before);
        assert_eq!(
            fs::read(base_prefix.join("system.reg")).unwrap(),
            original_registry
        );
    }
    if kind == "proton" {
        if let Ok(app_id) = std::env::var("PREFIXNEST_TEST_STEAM_APP_ID") {
            let version = std::env::var("PREFIXNEST_TEST_PROTON_VERSION").unwrap();
            let metadata_path = data.join("prefixes/game/prefix.json");
            let mut stored: Value =
                serde_json::from_slice(&fs::read(&metadata_path).unwrap()).unwrap();
            stored["runner"] = json!(fs::canonicalize(runner).unwrap());
            stored["steam_path"] = json!(fs::canonicalize(steam.unwrap()).unwrap());
            fs::write(&metadata_path, serde_json::to_vec(&stored).unwrap()).unwrap();
            let before = fs::read(prefix.join("system.reg")).unwrap();
            let installed = cli(&[
                "prefix",
                "install",
                "game",
                "--steam-app-id",
                &app_id,
                "--proton-version",
                &version,
                "--",
                "-q",
                "win7",
            ]);
            assert!(
                installed.status.success(),
                "Protontricks failed: {}",
                String::from_utf8_lossy(&installed.stderr)
            );
            assert_ne!(fs::read(prefix.join("system.reg")).unwrap(), before);
            assert_eq!(
                fs::read(base_prefix.join("system.reg")).unwrap(),
                original_registry
            );
        }
    }
    let removed = cli(&["prefix", "remove", "game", "--delete-files", "--yes"]);
    assert!(
        removed.status.success(),
        "{}",
        String::from_utf8_lossy(&removed.stderr)
    );
    assert!(!external.exists());
}

#[test]
#[ignore = "requires an installed Wine runner and a reflink-capable temporary directory"]
fn real_wine() {
    exercise(
        "wine",
        &std::env::var("PREFIXNEST_TEST_WINE").unwrap(),
        None,
    );
}

#[test]
#[ignore = "requires an installed Proton runner, Steam and a reflink-capable temporary directory"]
fn real_proton() {
    exercise(
        "proton",
        &std::env::var("PREFIXNEST_TEST_PROTON").unwrap(),
        Some(&std::env::var("PREFIXNEST_TEST_STEAM").unwrap()),
    );
}
