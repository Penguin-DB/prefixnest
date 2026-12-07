use super::*;
use flate2::{write::GzEncoder, Compression};
use std::io::Write;
use std::os::unix::fs::symlink;

fn local_source(path: PathBuf, subpath: PathBuf) -> Source {
    Source {
        kind: SourceKind::Wine,
        path: Some(path),
        url: None,
        sha256: None,
        subpath,
        runner: None,
        steam_path: None,
    }
}

#[test]
fn rejects_source_subpaths_that_escape() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    symlink(outside.path(), root.path().join("link")).unwrap();
    assert!(resolve(
        &local_source(root.path().to_path_buf(), "../outside".into()),
        root.path()
    )
    .is_err());
    assert!(resolve(
        &local_source(root.path().to_path_buf(), "link".into()),
        root.path()
    )
    .is_err());
}

#[test]
fn remote_sources_require_https_and_valid_hash() {
    let root = tempfile::tempdir().unwrap();
    assert!(download(
        "http://example.invalid/test.tar.gz",
        &"0".repeat(64),
        root.path()
    )
    .is_err());
    assert!(download("https://example.invalid/test.tar.gz", "bad", root.path()).is_err());
}

#[test]
#[ignore = "requires network access to a test archive"]
fn downloads_verifies_and_reuses_archive() {
    let root = tempfile::tempdir().unwrap();
    let url = std::env::var("PREFIXNEST_TEST_URL").unwrap();
    let sha256 = std::env::var("PREFIXNEST_TEST_SHA256").unwrap();
    let subpath = std::env::var("PREFIXNEST_TEST_SUBPATH").unwrap();
    let remote = Source {
        kind: SourceKind::Wine,
        path: None,
        url: Some(url.clone()),
        sha256: Some(sha256),
        subpath: subpath.into(),
        runner: None,
        steam_path: None,
    };
    let resolved = resolve(&remote, root.path()).unwrap();
    assert!(resolved.is_file());
    assert_eq!(resolved, resolve(&remote, root.path()).unwrap());
    assert!(download(&url, &"0".repeat(64), root.path()).is_err());
    assert!(!root.path().join("0".repeat(64)).exists());
}

#[test]
fn archive_cannot_write_through_external_symlink() {
    let root = tempfile::tempdir().unwrap();
    let output = root.path().join("output");
    let outside = root.path().join("outside");
    fs::create_dir(&output).unwrap();
    fs::create_dir(&outside).unwrap();
    let mut bytes = Vec::new();
    {
        let encoder = GzEncoder::new(&mut bytes, Compression::default());
        let mut archive = tar::Builder::new(encoder);
        let mut link = tar::Header::new_gnu();
        link.set_entry_type(tar::EntryType::Symlink);
        link.set_size(0);
        link.set_mode(0o777);
        link.set_link_name(&outside).unwrap();
        link.set_cksum();
        archive
            .append_data(&mut link, "escape", io::empty())
            .unwrap();
        let mut file = tar::Header::new_gnu();
        file.set_entry_type(tar::EntryType::Regular);
        file.set_size(1);
        file.set_mode(0o644);
        file.set_cksum();
        archive
            .append_data(&mut file, "escape/owned", &b"x"[..])
            .unwrap();
        archive.into_inner().unwrap().finish().unwrap();
    }
    assert!(extract_archive(&bytes[..], &output).is_err());
    assert!(!outside.join("owned").exists());
}

#[test]
fn extracts_supported_compressions_and_rejects_unknown_input() {
    let mut tar = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar);
        let mut file = tar::Header::new_gnu();
        file.set_size(7);
        file.set_mode(0o644);
        file.set_cksum();
        builder
            .append_data(&mut file, "file", &b"content"[..])
            .unwrap();
        builder.finish().unwrap();
    }
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    gzip.write_all(&tar).unwrap();
    let mut xz = xz2::write::XzEncoder::new(Vec::new(), 3);
    xz.write_all(&tar).unwrap();
    let archives = [
        gzip.finish().unwrap(),
        xz.finish().unwrap(),
        zstd::stream::encode_all(&tar[..], 3).unwrap(),
    ];
    for data in archives {
        let output = tempfile::tempdir().unwrap();
        extract_archive(&data[..], output.path()).unwrap();
        assert_eq!(fs::read(output.path().join("file")).unwrap(), b"content");
    }
    let output = tempfile::tempdir().unwrap();
    assert!(extract_archive(&b"not an archive"[..], output.path()).is_err());
}
