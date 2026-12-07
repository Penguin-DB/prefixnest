use super::*;
use std::os::unix::fs::symlink;

#[test]
fn rejects_nonempty_destination() {
    let source = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    fs::write(destination.path().join("existing"), "keep").unwrap();
    assert!(reflink_directory(source.path(), destination.path()).is_err());
    assert_eq!(
        fs::read_to_string(destination.path().join("existing")).unwrap(),
        "keep"
    );
}

#[test]
fn clones_without_following_symlinks_and_isolates_writes() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source");
    let destination = root.path().join("destination");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&destination).unwrap();
    fs::write(source.join("registry"), "original").unwrap();
    symlink("/tmp", source.join("external")).unwrap();
    let probe = root.path().join("probe");
    let supported = Command::new("cp")
        .args(["--reflink=always", "--"])
        .arg(source.join("registry"))
        .arg(&probe)
        .status()
        .unwrap()
        .success();
    if !supported {
        eprintln!("Skipping reflink test: temporary filesystem does not support reflinks");
        return;
    }
    reflink_directory(&source, &destination).unwrap();
    fs::write(destination.join("registry"), "changed").unwrap();
    assert_eq!(
        fs::read_to_string(source.join("registry")).unwrap(),
        "original"
    );
    assert_eq!(
        fs::read_link(destination.join("external")).unwrap(),
        Path::new("/tmp")
    );
}

#[test]
#[ignore = "requires Btrfs, filefrag and a reflink-capable temporary directory"]
fn reflink_shares_physical_extents() {
    use std::io::Write;
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source");
    let destination = root.path().join("destination");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&destination).unwrap();
    let mut file = fs::File::create(source.join("data")).unwrap();
    let mut state = 0x1234_5678u32;
    let bytes: Vec<u8> = (0..8 * 1024 * 1024)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .collect();
    file.write_all(&bytes).unwrap();
    file.sync_all().unwrap();
    reflink_directory(&source, &destination).unwrap();
    let result = Command::new("filefrag")
        .arg("-v")
        .arg(source.join("data"))
        .arg(destination.join("data"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report = String::from_utf8(result.stdout).unwrap();
    eprintln!("{report}");
    assert!(
        report.matches("shared").count() >= 2,
        "expected shared physical extents"
    );
    assert_eq!(
        fs::metadata(destination.join("data")).unwrap().len(),
        bytes.len() as u64
    );
}
