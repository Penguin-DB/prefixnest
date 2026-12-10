use serde_json::{json, Value};
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

struct Fixture {
    temp: tempfile::TempDir,
    bin: PathBuf,
}

impl Fixture {
    fn new(kind: &str) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let bin = root.join("bin");
        fs::create_dir(&bin).unwrap();
        fs::create_dir_all(bin.join("files/bin")).unwrap();
        fs::create_dir(root.join("steam")).unwrap();
        script(&bin.join("wineserver"), "#!/bin/sh\nexit 0\n");
        script(&bin.join("files/bin/wineserver"), "#!/bin/sh\nexit 0\n");
        script(
            &bin.join("wine"),
            r#"#!/bin/sh
if [ "$1" = wineboot ]; then
  mkdir -p "$WINEPREFIX/drive_c/windows"
  printf original > "$WINEPREFIX/system.reg"
elif [ "$(basename "$1")" = installer.exe ]; then
  printf '%s\n' "$PWD" "$@" > "$WINEPREFIX/installer-call"
  mkdir -p "$WINEPREFIX/drive_c/Game Dir"
  touch "$WINEPREFIX/drive_c/Game Dir/game.exe" "$WINEPREFIX/drive_c/windows/system.exe"
elif [ "$1" = slow.exe ]; then
  touch "$WINEPREFIX/running"
  sleep 3
elif [ "$1" = fail.exe ]; then
  touch "$WINEPREFIX/partial"
  exit 7
else
  printf '%s\n' "$PWD" "$@" > "$WINEPREFIX/call"
fi
echo runner-output
"#,
        );
        script(
            &bin.join("proton"),
            r#"#!/bin/sh
if [ "$2" = wineboot.exe ]; then
  mkdir -p "$STEAM_COMPAT_DATA_PATH/pfx/drive_c"
  printf original > "$STEAM_COMPAT_DATA_PATH/pfx/system.reg"
else
  printf '%s\n' "$@" > "$STEAM_COMPAT_DATA_PATH/pfx/call"
fi
"#,
        );
        script(
            &bin.join("winetricks"),
            r#"#!/bin/sh
if [ "$1" = wait ]; then touch "$WINEPREFIX/running"; sleep 3; fi
printf '%s\n' "$WINE" "$WINESERVER" "$@" > "$WINEPREFIX/tricks"
echo component-output
"#,
        );
        script(
            &bin.join("protontricks"),
            r#"#!/bin/sh
export PROTON_PATH="$FAKE_PROTON_PATH"
export WINEPREFIX="$STEAM_COMPAT_DATA_PATH/pfx"
if [ -n "$FAKE_PREFIX" ]; then export WINEPREFIX="$FAKE_PREFIX"; fi
shift 2
exec "$WINETRICKS" "$@"
"#,
        );
        let mut source = json!({"kind": kind, "path": bin.join(kind)});
        if kind == "proton" {
            source["steam_path"] = json!(root.join("steam"));
        }
        fs::write(
            root.join("config.json"),
            serde_json::to_vec(&json!({"sources": {"runner": source}})).unwrap(),
        )
        .unwrap();
        let fixture = Self { temp, bin };
        fixture.ok(&["base", "create", "base", "--source", "runner"]);
        fixture
    }

    fn root(&self) -> &Path {
        self.temp.path()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_prefixnest"));
        let mut paths = vec![self.bin.clone()];
        paths.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        command
            .arg("--data-dir")
            .arg(self.root().join("data"))
            .arg("--config")
            .arg(self.root().join("config.json"))
            .args(args)
            .env("PATH", std::env::join_paths(paths).unwrap())
            .env("FAKE_PROTON_PATH", &self.bin);
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> Value {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }

    fn create_prefix(&self) -> bool {
        self.create_prefix_named("game")
    }

    fn create_prefix_named(&self, name: &str) -> bool {
        let output = self.run(&["prefix", "create", name, "--base", "base"]);
        if output.status.success() {
            return true;
        }
        let probe = self.root().join("probe");
        let input = self.root().join("data/bases/base/data");
        let input = if input.join("pfx").exists() {
            input.join("pfx/system.reg")
        } else {
            input.join("system.reg")
        };
        let supported = Command::new("cp")
            .args(["--reflink=always", "--"])
            .arg(input)
            .arg(probe)
            .status()
            .unwrap()
            .success();
        assert!(!supported, "{}", String::from_utf8_lossy(&output.stderr));
        false
    }
}

fn script(path: &Path, content: &str) {
    fs::write(path, content).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn quickstart_installs_and_registers_an_application() {
    let fixture = Fixture::new("wine");
    if !fixture.create_prefix_named("probe") {
        return;
    }
    let installer = fixture.root().join("installer.exe");
    script(&installer, "#!/bin/sh\nexit 0\n");

    let value = fixture.ok(&[
        "quickstart",
        "game",
        "--source",
        "runner",
        "--installer",
        installer.to_str().unwrap(),
        "--exe",
        "Game Dir/game.exe",
        "--run",
    ]);

    assert_eq!(value["prefix"], "game");
    assert_eq!(value["base"], "game-base");
    assert_eq!(value["kind"], "wine");
    assert_eq!(value["run"], true);
    assert_eq!(value["app"]["name"], "game");
    assert_eq!(value["app"]["prefix"], "game");
    assert!(value["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .any(|candidate| candidate == "Game Dir/game.exe"));
}

#[test]
fn quickstart_prefix_only_uses_an_existing_base() {
    let fixture = Fixture::new("wine");
    if !fixture.create_prefix_named("probe") {
        return;
    }
    let value = fixture.ok(&[
        "quickstart",
        "standalone",
        "--base",
        "base",
        "--prefix-only",
    ]);

    assert_eq!(value["prefix"], "standalone");
    assert_eq!(value["base"], "base");
    assert_eq!(value["kind"], "wine");
}

fn managed_prefix(f: &Fixture, name: &str, external: Option<&Path>) -> PathBuf {
    let prefix_dir = f.root().join("data/prefixes").join(name);
    fs::create_dir_all(&prefix_dir).unwrap();
    let data = external
        .map(Path::to_path_buf)
        .unwrap_or_else(|| prefix_dir.join("data"));
    fs::create_dir_all(data.join("drive_c")).unwrap();
    fs::create_dir_all(data.join("dosdevices")).unwrap();
    fs::write(data.join("system.reg"), "registry").unwrap();
    std::os::unix::fs::symlink("../drive_c", data.join("dosdevices/c:")).unwrap();
    std::os::unix::fs::symlink("/", data.join("dosdevices/z:")).unwrap();

    let mut metadata = json!({
        "name": name,
        "base": "base",
        "kind": "wine",
        "path": data,
        "runner": f.bin.join("wine"),
        "steam_path": null
    });
    if let Some(external) = external {
        let identity = fs::symlink_metadata(external).unwrap();
        metadata["external"] = json!({
            "data": external,
            "device": identity.dev(),
            "inode": identity.ino()
        });
    }
    fs::write(
        prefix_dir.join("prefix.json"),
        serde_json::to_vec(&metadata).unwrap(),
    )
    .unwrap();
    data
}

#[test]
fn desktop_open_runs_exe_and_msi_in_selected_prefix() {
    let f = Fixture::new("wine");
    if !f.create_prefix() {
        return;
    }
    let prefix = f.root().join("data/prefixes/game/data");
    fs::create_dir(prefix.join("dosdevices")).unwrap();
    std::os::unix::fs::symlink("/", prefix.join("dosdevices/z:")).unwrap();
    let exe = f.root().join("game setup.EXE");
    let msi = f.root().join("install.msi");
    fs::write(&exe, "").unwrap();
    fs::write(&msi, "").unwrap();
    script(&f.bin.join("zenity"), "#!/bin/sh\nprintf 'game\\n'\n");

    f.ok(&["desktop", "open", exe.to_str().unwrap()]);
    let call = fs::read_to_string(prefix.join("call")).unwrap();
    assert!(call.contains(exe.to_str().unwrap()));
    assert!(call.starts_with(f.root().to_str().unwrap()));

    f.ok(&["desktop", "open", "--prefix", "game", msi.to_str().unwrap()]);
    let call = fs::read_to_string(prefix.join("call")).unwrap();
    assert!(call.contains("msiexec.exe\n/i\nZ:\\"));
    assert!(call.contains("install.msi"));
    let unsupported = f.root().join("data.txt");
    fs::write(&unsupported, "").unwrap();
    assert!(!f
        .run(&[
            "desktop",
            "open",
            "--prefix",
            "game",
            unsupported.to_str().unwrap()
        ])
        .status
        .success());
}

#[test]
fn managed_prefix_backup_restores_to_a_new_name_without_overwriting() {
    let f = Fixture::new("wine");
    let original = managed_prefix(&f, "game", None);
    fs::write(original.join("drive_c/save.dat"), "save data").unwrap();
    let long_path = Path::new("drive_c")
        .join("a".repeat(80))
        .join("b".repeat(40))
        .join("long-name.exe");
    fs::create_dir_all(original.join(&long_path).parent().unwrap()).unwrap();
    fs::write(original.join(&long_path), "long path data").unwrap();
    let secret = f.root().join("outside-secret");
    fs::write(&secret, "must not be copied through a symlink").unwrap();
    std::os::unix::fs::symlink(&secret, original.join("drive_c/outside-link")).unwrap();
    let backup = f.root().join("game.tar.zst");

    f.ok(&[
        "prefix",
        "backup",
        "game",
        "--output",
        backup.to_str().unwrap(),
    ]);
    assert!(!f
        .run(&[
            "prefix",
            "backup",
            "game",
            "--output",
            backup.to_str().unwrap(),
        ])
        .status
        .success());

    f.ok(&[
        "prefix",
        "restore",
        backup.to_str().unwrap(),
        "--name",
        "restored",
    ]);
    let restored = f.root().join("data/prefixes/restored/data");
    assert_eq!(
        fs::read_to_string(restored.join("drive_c/save.dat")).unwrap(),
        "save data"
    );
    assert_eq!(
        fs::read_to_string(restored.join(&long_path)).unwrap(),
        "long path data"
    );
    assert_eq!(
        fs::read_link(restored.join("dosdevices/c:")).unwrap(),
        Path::new("../drive_c")
    );
    assert_eq!(
        fs::read_link(restored.join("dosdevices/z:")).unwrap(),
        Path::new("/")
    );
    assert_eq!(
        fs::read_link(restored.join("drive_c/outside-link")).unwrap(),
        secret
    );
    let metadata: Value = serde_json::from_slice(
        &fs::read(f.root().join("data/prefixes/restored/prefix.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(metadata["name"], "restored");
    assert_eq!(metadata["path"].as_str(), Some(restored.to_str().unwrap()));

    fs::write(restored.join("drive_c/save.dat"), "keep this").unwrap();
    assert!(!f
        .run(&[
            "prefix",
            "restore",
            backup.to_str().unwrap(),
            "--name",
            "restored",
        ])
        .status
        .success());
    assert_eq!(
        fs::read_to_string(restored.join("drive_c/save.dat")).unwrap(),
        "keep this"
    );
}

#[test]
fn external_prefix_backup_is_rejected_and_restore_rejects_bad_archives() {
    let f = Fixture::new("wine");
    let external = f.root().join("external");
    fs::create_dir(&external).unwrap();
    managed_prefix(&f, "external", Some(&external));
    let backup = f.root().join("backup.tar.zst");
    let output = f.run(&[
        "prefix",
        "backup",
        "external",
        "--output",
        backup.to_str().unwrap(),
    ]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("external prefixes"));
    assert!(external.join("system.reg").is_file());

    let corrupt = f.root().join("corrupt.tar.zst");
    fs::write(&corrupt, b"not an archive").unwrap();
    assert!(!f
        .run(&[
            "prefix",
            "restore",
            corrupt.to_str().unwrap(),
            "--name",
            "corrupt",
        ])
        .status
        .success());
    assert!(!f.root().join("data/prefixes/corrupt").exists());
}

#[test]
fn restore_rejects_archive_paths_outside_the_staging_directory() {
    use std::io::Write;

    let f = Fixture::new("wine");
    let archive_path = f.root().join("traversal.tar.zst");
    let mut archive = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_size(6);
    header.set_cksum();
    archive
        .append_data(&mut header, "escape", &b"escape"[..])
        .unwrap();
    let mut contents = archive.into_inner().unwrap();
    contents[..100].fill(0);
    contents[..9].copy_from_slice(b"../escape");
    contents[148..156].fill(b' ');
    let checksum: u64 = contents[..512].iter().map(|byte| u64::from(*byte)).sum();
    let checksum = format!("{checksum:06o}\0 ");
    contents[148..156].copy_from_slice(checksum.as_bytes());
    let mut encoder =
        zstd::stream::Encoder::new(fs::File::create(&archive_path).unwrap(), 1).unwrap();
    encoder.write_all(&contents).unwrap();
    encoder.finish().unwrap();

    assert!(!f
        .run(&[
            "prefix",
            "restore",
            archive_path.to_str().unwrap(),
            "--name",
            "escaped",
        ])
        .status
        .success());
    assert!(!f.root().join("escape").exists());
    assert!(!f.root().join("data/prefixes/escaped").exists());
}

#[test]
fn doctor_checks_registered_prefix_runners_without_launching_them() {
    let f = Fixture::new("wine");
    managed_prefix(&f, "game", None);
    managed_prefix(&f, "healthy", None);
    script(
        &f.bin.join("wineserver"),
        "#!/bin/sh\ntouch \"$FAKE_WINESERVER_RAN\"\nexit 0\n",
    );
    let prefix_file = f.root().join("data/prefixes/game/prefix.json");
    let mut metadata: Value = serde_json::from_slice(&fs::read(&prefix_file).unwrap()).unwrap();
    metadata["runner"] = json!(f.root().join("missing-wine"));
    fs::write(&prefix_file, serde_json::to_vec(&metadata).unwrap()).unwrap();

    let wineserver_marker = f.root().join("wineserver-ran");
    let output = f
        .command(&["doctor"])
        .env("FAKE_WINESERVER_RAN", &wineserver_marker)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let checks = report["checks"].as_array().unwrap();
    assert!(checks
        .iter()
        .any(|check| { check["name"] == "prefix:game:runner" && check["status"] == "error" }));
    assert!(checks
        .iter()
        .any(|check| { check["name"] == "prefix:healthy:wineserver" && check["status"] == "ok" }));
    assert!(!wineserver_marker.exists());
}

#[test]
fn shared_components_and_application_lifecycle() {
    let f = Fixture::new("wine");
    f.ok(&["base", "install", "base", "corefonts"]);
    let base = f.root().join("data/bases/base/data");
    assert!(fs::read_to_string(base.join("tricks"))
        .unwrap()
        .contains("corefonts"));
    let base_tricks = fs::read_to_string(base.join("tricks")).unwrap();
    assert!(base_tricks.contains(f.bin.join("wine").to_str().unwrap()));
    assert!(base_tricks.contains(f.bin.join("wineserver").to_str().unwrap()));
    if !f.create_prefix() {
        return;
    }
    let prefix = f.root().join("data/prefixes/game/data");
    assert!(prefix.join("tricks").exists());
    f.ok(&["prefix", "install", "game", "vcrun2022"]);
    assert!(fs::read_to_string(prefix.join("tricks"))
        .unwrap()
        .contains("vcrun2022"));
    assert!(fs::read_to_string(base.join("tricks"))
        .unwrap()
        .contains("corefonts"));
    f.ok(&["base", "configure", "base"]);
    f.ok(&["prefix", "configure", "game"]);
    assert!(fs::read_to_string(prefix.join("call"))
        .unwrap()
        .contains("winecfg"));
    let installer = f.root().join("installer.exe");
    fs::write(&installer, "installer").unwrap();
    let installed = f.ok(&[
        "app",
        "install",
        "game",
        installer.to_str().unwrap(),
        "--",
        "/silent",
    ]);
    assert_eq!(installed["candidates"], json!(["Game Dir/game.exe"]));
    let installer_call = fs::read_to_string(prefix.join("installer-call")).unwrap();
    assert!(installer_call.contains("installer.exe\n/silent\n"));
    assert!(installer_call.starts_with(f.root().to_str().unwrap()));
    std::os::unix::fs::symlink(&installer, prefix.join("drive_c/link.exe")).unwrap();
    let non_utf8 = prefix
        .join("drive_c")
        .join(std::ffi::OsString::from_vec(b"\xff.exe".to_vec()));
    fs::write(&non_utf8, "").unwrap();
    let invalid = f.run(&["app", "discover", "game"]);
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("UTF-8"));
    fs::remove_file(non_utf8).unwrap();
    assert!(!f
        .run(&["app", "add", "bad", "--prefix", "game", "--exe", "link.exe"])
        .status
        .success());
    assert!(!f
        .run(&[
            "app",
            "add",
            "bad",
            "--prefix",
            "game",
            "--exe",
            "../system.reg"
        ])
        .status
        .success());
    f.ok(&[
        "app",
        "add",
        "my-game",
        "--prefix",
        "game",
        "--exe",
        "Game Dir/game.exe",
    ]);
    assert_eq!(f.ok(&["app", "list"])[0]["exe"], "Game Dir/game.exe");
    f.ok(&["app", "run", "my-game", "--", "--arg", "two words"]);
    let call = fs::read_to_string(prefix.join("call")).unwrap();
    assert!(call.contains("Game Dir/game.exe\n--arg\ntwo words\n"));
    assert!(call.starts_with(prefix.join("drive_c/Game Dir").to_str().unwrap()));
    assert!(!f
        .run(&["prefix", "run", "game", "fail.exe"])
        .status
        .success());
    assert!(prefix.join("partial").exists());
    let missing_tool = f
        .command(&["prefix", "install", "game", "corefonts"])
        .env("PATH", f.root().join("missing"))
        .output()
        .unwrap();
    assert!(!missing_tool.status.success());
    assert!(
        String::from_utf8_lossy(&missing_tool.stderr).contains("could not start dependency tool")
    );
    assert!(!f
        .run(&["prefix", "remove", "game", "--yes"])
        .status
        .success());
    f.ok(&["app", "remove", "my-game"]);
    assert!(prefix.join("drive_c/Game Dir/game.exe").exists());
    f.ok(&["prefix", "remove", "game", "--yes"]);
}

#[test]
fn protontricks_checks_selected_prefix_and_runner() {
    let f = Fixture::new("proton");
    assert!(!f
        .run(&["base", "install", "base", "corefonts"])
        .status
        .success());
    f.ok(&[
        "base",
        "install",
        "base",
        "--steam-app-id",
        "123",
        "--proton-version",
        "test",
        "corefonts",
    ]);
    if !f.create_prefix() {
        return;
    }
    let prefix = f.root().join("data/prefixes/game/data/pfx");
    assert!(prefix.join("tricks").exists());
    f.ok(&["prefix", "run", "game", "cmd.exe", "--", "/c", "exit", "0"]);
    assert_eq!(
        fs::read_to_string(prefix.join("call")).unwrap(),
        "run\ncmd.exe\n/c\nexit\n0\n"
    );
    f.ok(&["prefix", "configure", "game"]);
    assert_eq!(
        fs::read_to_string(prefix.join("call")).unwrap(),
        "run\nwinecfg.exe\n"
    );
    let output = f
        .command(&[
            "prefix",
            "install",
            "game",
            "--steam-app-id",
            "123",
            "--proton-version",
            "wrong",
            "vcrun2022",
        ])
        .env("FAKE_PROTON_PATH", f.root())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!fs::read_to_string(prefix.join("tricks"))
        .unwrap()
        .contains("vcrun2022"));
    let other = f.root().join("wrong-prefix");
    fs::create_dir(&other).unwrap();
    let output = f
        .command(&[
            "prefix",
            "install",
            "game",
            "--steam-app-id",
            "123",
            "--proton-version",
            "test",
            "vcrun2022",
        ])
        .env("FAKE_PREFIX", &other)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!other.join("tricks").exists());
}

#[test]
fn running_prefix_does_not_block_other_commands_or_allow_removal() {
    let f = Fixture::new("wine");
    if !f.create_prefix() {
        return;
    }
    let mut child = f
        .command(&["prefix", "run", "game", "slow.exe"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let marker = f.root().join("data/prefixes/game/data/running");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !marker.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(marker.exists());
    f.ok(&["prefix", "list"]);
    f.ok(&["prefix", "run", "game", "another.exe"]);
    assert!(!f
        .run(&["prefix", "remove", "game", "--yes"])
        .status
        .success());
    assert!(child.wait().unwrap().success());
}

#[test]
fn running_a_replaced_external_prefix_is_rejected() {
    let f = Fixture::new("wine");
    if !f.create_prefix() {
        return;
    }

    let external = f.root().join("external");
    f.ok(&[
        "prefix",
        "create",
        "external",
        "--base",
        "base",
        "--path",
        external.to_str().unwrap(),
    ]);
    fs::rename(&external, f.root().join("original")).unwrap();
    fs::create_dir(&external).unwrap();
    fs::create_dir(external.join("drive_c")).unwrap();
    fs::write(external.join("system.reg"), "replacement").unwrap();
    let output = f.run(&["prefix", "run", "external", "program.exe"]);
    assert!(!output.status.success());
    assert!(!external.join("call").exists());
    assert_eq!(
        fs::read_to_string(external.join("system.reg")).unwrap(),
        "replacement"
    );
}

#[test]
fn base_cannot_be_cloned_while_components_are_being_installed() {
    let f = Fixture::new("wine");
    let mut child = f
        .command(&["base", "install", "base", "wait"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let marker = f.root().join("data/bases/base/data/running");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !marker.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(marker.exists());
    f.ok(&["base", "list"]);
    let result = f.run(&["prefix", "create", "game", "--base", "base"]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("in use"));
    assert!(!f.root().join("data/prefixes/game").exists());
    assert!(child.wait().unwrap().success());
}
