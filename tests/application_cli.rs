use serde_json::{json, Value};
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::PermissionsExt;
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
        let output = self.run(&["prefix", "create", "game", "--base", "base"]);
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
