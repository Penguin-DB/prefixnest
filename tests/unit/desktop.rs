use super::*;
use std::os::unix::fs::symlink;

#[test]
fn desktop_arguments_escape_field_codes_and_quotes() {
    assert_eq!(
        desktop_arg("/home/test/a %b \"x\"".as_ref()).unwrap(),
        "\"/home/test/a %%b \\\"x\\\"\""
    );
    assert!(desktop_arg("bad\nline".as_ref()).is_err());
}

#[test]
fn msi_path_requires_a_root_z_drive() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir(temp.path().join("dosdevices")).unwrap();
    let z = temp.path().join("dosdevices/z:");
    symlink("/", &z).unwrap();
    assert_eq!(
        msi_path(temp.path(), Path::new("/tmp/a file.msi")).unwrap(),
        OsString::from("Z:\\tmp\\a file.msi")
    );
    fs::remove_file(&z).unwrap();
    symlink(temp.path(), &z).unwrap();
    assert!(msi_path(temp.path(), Path::new("/tmp/a.msi")).is_err());
}
