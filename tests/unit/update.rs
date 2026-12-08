use super::*;
use flate2::{write::GzEncoder, Compression};

fn release() -> Release {
    Release {
        tag_name: "v1.2.3".into(),
        draft: false,
        prerelease: false,
        assets: vec![Asset {
            name: "prefixnest-v1.2.3-x86_64-unknown-linux-gnu.tar.gz".into(),
            browser_download_url: "https://github.com/Penguin-DB/prefixnest/releases/download/v1.2.3/prefixnest-v1.2.3-x86_64-unknown-linux-gnu.tar.gz".into(),
            size: 20,
            digest: Some(format!("sha256:{}", "a".repeat(64))),
        }],
    }
}

#[test]
fn release_versions_must_be_stable_and_canonical() {
    let mut release = release();
    assert_eq!(release_version(&release).unwrap(), Version::new(1, 2, 3));
    release.tag_name = "v1.2.3-rc.1".into();
    assert!(release_version(&release).is_err());
    release.prerelease = true;
    assert_eq!(
        release_version(&release).unwrap(),
        Version::parse("1.2.3-rc.1").unwrap()
    );
    release.prerelease = false;
    release.tag_name = "v01.2.3".into();
    assert!(release_version(&release).is_err());
    release.tag_name = "v1.2.3".into();
    release.prerelease = true;
    assert!(release_version(&release).is_err());
}

#[test]
fn release_asset_must_match_exact_name_url_and_digest() {
    let mut release = release();
    let target = "x86_64-unknown-linux-gnu";
    assert!(select_asset(&release, target).is_ok());
    release.assets[0].digest = None;
    assert!(select_asset(&release, target).is_err());
    release.assets[0].digest = Some(format!("sha256:{}", "a".repeat(64)));
    release.assets[0].browser_download_url = "https://example.org/archive".into();
    assert!(select_asset(&release, target).is_err());
    assert!(select_asset(&release, "aarch64-unknown-linux-gnu").is_err());
}

#[test]
fn extracts_only_expected_regular_executable() {
    let temp = tempfile::tempdir().unwrap();
    let archive_path = temp.path().join("archive.tar.gz");
    let archive = File::create(&archive_path).unwrap();
    let mut tar = tar::Builder::new(GzEncoder::new(archive, Compression::default()));
    let mut header = tar::Header::new_gnu();
    header.set_size(6);
    header.set_mode(0o755);
    header.set_cksum();
    tar.append_data(&mut header, "package/bin/prefixnest", &b"binary"[..])
        .unwrap();
    tar.into_inner().unwrap().finish().unwrap();
    let output_path = temp.path().join("output");
    let mut output = File::create(&output_path).unwrap();
    extract_binary(&archive_path, "package/bin/prefixnest", &mut output).unwrap();
    assert_eq!(fs::read(&output_path).unwrap(), b"binary");
    assert!(extract_binary(&archive_path, "other/bin/prefixnest", &mut output).is_err());
}

#[test]
fn replacement_executes_with_closed_file_and_rejects_wrong_version() {
    let temp = tempfile::tempdir().unwrap();
    let archive_path = temp.path().join("archive.tar.gz");
    let archive = File::create(&archive_path).unwrap();
    let mut tar = tar::Builder::new(GzEncoder::new(archive, Compression::default()));
    let script = b"#!/bin/sh\nprintf 'prefixnest 1.2.3\\n'\n";
    let mut header = tar::Header::new_gnu();
    header.set_size(script.len() as u64);
    header.set_mode(0o755);
    header.set_cksum();
    tar.append_data(&mut header, "package/bin/prefixnest", &script[..])
        .unwrap();
    tar.into_inner().unwrap().finish().unwrap();

    let path = "package/bin/prefixnest";
    assert!(prepare_replacement(&archive_path, path, temp.path(), &Version::new(1, 2, 4)).is_err());
    let staged =
        prepare_replacement(&archive_path, path, temp.path(), &Version::new(1, 2, 3)).unwrap();
    assert_eq!(fs::read(&staged).unwrap(), script);
}

#[test]
fn rejects_symlink_and_duplicate_executables() {
    let temp = tempfile::tempdir().unwrap();
    let archive_path = temp.path().join("archive.tar.gz");
    let expected = "package/bin/prefixnest";
    let mut tar = tar::Builder::new(GzEncoder::new(
        File::create(&archive_path).unwrap(),
        Compression::default(),
    ));
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::Symlink);
    header.set_size(0);
    header.set_mode(0o777);
    header.set_link_name("/outside").unwrap();
    header.set_cksum();
    tar.append_data(&mut header, expected, io::empty()).unwrap();
    tar.into_inner().unwrap().finish().unwrap();
    let mut output = File::create(temp.path().join("output")).unwrap();
    assert!(extract_binary(&archive_path, expected, &mut output).is_err());

    let mut tar = tar::Builder::new(GzEncoder::new(
        File::create(&archive_path).unwrap(),
        Compression::default(),
    ));
    for contents in [b"one", b"two"] {
        let mut header = tar::Header::new_gnu();
        header.set_size(contents.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append_data(&mut header, expected, &contents[..])
            .unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap();
    assert!(extract_binary(&archive_path, expected, &mut output).is_err());
}
