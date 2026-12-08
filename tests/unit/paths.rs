use super::*;
use std::fs;
use std::os::unix::fs::MetadataExt;

#[test]
fn detects_mounts_including_escaped_and_nested_paths() {
    let info = b"10 1 0:1 / /home rw - btrfs /dev/a rw\n11 10 0:2 / /home/games/my\\040game/data rw - tmpfs tmpfs rw\n";
    assert!(contains_mount(Path::new("/home/games/my game"), info).unwrap());
    assert!(contains_mount(Path::new("/home/games/my game/data"), info).unwrap());
    assert!(!contains_mount(Path::new("/home/games/my"), info).unwrap());
    assert!(contains_mount(Path::new("/home/games"), b"broken\n").is_err());
}

#[test]
fn publish_never_replaces_existing_directory() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("stage");
    let destination = temp.path().join("existing");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&destination).unwrap();
    fs::write(source.join("source-file"), "source").unwrap();
    fs::write(destination.join("keep"), "original").unwrap();
    assert!(publish_new(&source, &destination).is_err());
    assert_eq!(
        fs::read_to_string(destination.join("keep")).unwrap(),
        "original"
    );
    assert!(source.join("source-file").exists());
    let target = temp.path().join("new");
    publish_new(&source, &target).unwrap();
    assert!(target.join("source-file").exists());
}

#[test]
fn removes_verified_directory_without_following_symlinks() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("external");
    let outside = temp.path().join("outside");
    fs::create_dir_all(target.join("nested")).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(target.join("nested/file"), "prefix").unwrap();
    fs::write(outside.join("keep"), "outside").unwrap();
    std::os::unix::fs::symlink(&outside, target.join("external-link")).unwrap();
    let metadata = fs::symlink_metadata(&target).unwrap();

    remove_external_directory(&target, metadata.dev(), metadata.ino()).unwrap();

    assert!(!target.exists());
    assert_eq!(fs::read_to_string(outside.join("keep")).unwrap(), "outside");
}

#[test]
fn refuses_to_remove_replacement_directory() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("external");
    let moved = temp.path().join("original");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("keep"), "original").unwrap();
    let metadata = fs::symlink_metadata(&target).unwrap();
    fs::rename(&target, &moved).unwrap();
    fs::create_dir(&target).unwrap();
    fs::write(target.join("keep"), "replacement").unwrap();

    assert!(remove_external_directory(&target, metadata.dev(), metadata.ino()).is_err());

    assert_eq!(
        fs::read_to_string(target.join("keep")).unwrap(),
        "replacement"
    );
    assert_eq!(fs::read_to_string(moved.join("keep")).unwrap(), "original");
}
