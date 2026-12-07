use crate::Result;
use std::ffi::{CString, OsString};
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

pub fn new_external_path(path: &Path, root: &Path) -> Result<PathBuf> {
    if !path.is_absolute() {
        return Err("external path must be absolute".into());
    }
    let name = path
        .file_name()
        .ok_or("external path must name a new directory")?;
    let parent = fs::canonicalize(path.parent().ok_or("external path has no parent")?)?;
    if parent.starts_with(root) {
        return Err("external prefix cannot be inside the managed data directory".into());
    }
    Ok(parent.join(name))
}

pub fn publish_new(source: &Path, destination: &Path) -> Result<()> {
    let source = CString::new(source.as_os_str().as_bytes())?;
    let destination = CString::new(destination.as_os_str().as_bytes())?;
    // A normal rename can replace an existing empty directory.
    if unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            source.as_ptr(),
            libc::AT_FDCWD,
            destination.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

fn unescape_mountpoint(value: &[u8]) -> Result<PathBuf> {
    let mut result = Vec::new();
    let mut i = 0;
    while i < value.len() {
        if value[i] == b'\\' {
            if i + 3 >= value.len()
                || !value[i + 1..i + 4]
                    .iter()
                    .all(|b| (b'0'..=b'7').contains(b))
            {
                return Err("invalid escape in mount information".into());
            }
            let byte = u16::from(value[i + 1] - b'0') * 64
                + u16::from(value[i + 2] - b'0') * 8
                + u16::from(value[i + 3] - b'0');
            if byte == 0 || byte > 255 {
                return Err("invalid mountpoint".into());
            }
            result.push(byte as u8);
            i += 4;
        } else {
            result.push(value[i]);
            i += 1;
        }
    }
    let path = PathBuf::from(OsString::from_vec(result));
    if !path.is_absolute() {
        return Err("invalid mountpoint".into());
    }
    Ok(path)
}

fn contains_mount(target: &Path, info: &[u8]) -> Result<bool> {
    for line in info.split(|b| *b == b'\n').filter(|line| !line.is_empty()) {
        let mount = line
            .split(|b| *b == b' ')
            .nth(4)
            .ok_or("invalid mount information")?;
        if unescape_mountpoint(mount)?.starts_with(target) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn ensure_no_mounts(path: &Path) -> Result<()> {
    let path = fs::canonicalize(path)?;
    let info = fs::read("/proc/self/mountinfo")?;
    if contains_mount(&path, &info)? {
        return Err(format!("refusing to delete {}: it contains a mount", path.display()).into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/paths.rs"]
mod tests;
