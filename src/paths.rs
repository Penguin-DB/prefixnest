use crate::Result;
use std::ffi::{CStr, CString, OsString};
use std::fs::{self, File};
use std::os::fd::{AsRawFd, FromRawFd};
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
    ensure_no_mounts_at(&path, &info)
}

#[cfg(test)]
pub(crate) fn ensure_no_mounts_with_info(path: &Path, info: &[u8]) -> Result<()> {
    let path = fs::canonicalize(path)?;
    ensure_no_mounts_at(&path, info)
}

fn ensure_no_mounts_at(path: &Path, info: &[u8]) -> Result<()> {
    if contains_mount(path, info)? {
        return Err(format!("refusing to delete {}: it contains a mount", path.display()).into());
    }
    Ok(())
}

pub fn remove_external_directory(path: &Path, device: u64, inode: u64) -> Result<()> {
    let name = path
        .file_name()
        .ok_or("external path must name a directory")?;
    let name = CString::new(name.as_bytes())?;
    let parent_path = fs::canonicalize(path.parent().ok_or("external path has no parent")?)?;
    let parent = File::open(parent_path)?;
    let parent_fd = parent.as_raw_fd();
    let root = open_directory_at(parent_fd, &name)?;
    let root_stat = stat_fd(root.as_raw_fd())?;
    ensure_identity(&root_stat, device, inode)?;
    let linked_root_stat = stat_at(parent_fd, &name)?;
    ensure_identity(&linked_root_stat, root_stat.st_dev, root_stat.st_ino)?;
    let root_mount_id = mount_id(root.as_raw_fd())?;

    remove_directory_contents(root.as_raw_fd(), root_mount_id)?;
    let current_stat = stat_at(parent_fd, &name)?;
    ensure_identity(&current_stat, root_stat.st_dev, root_stat.st_ino)?;
    if unsafe { libc::unlinkat(parent_fd, name.as_ptr(), libc::AT_REMOVEDIR) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

fn open_directory_at(parent_fd: libc::c_int, name: &CStr) -> Result<File> {
    let fd = unsafe {
        libc::openat(
            parent_fd,
            name.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            0,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn stat_fd(fd: libc::c_int) -> Result<libc::stat> {
    let mut stat = unsafe { std::mem::zeroed::<libc::stat>() };
    if unsafe { libc::fstat(fd, &mut stat) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(stat)
}

fn stat_at(parent_fd: libc::c_int, name: &CStr) -> Result<libc::stat> {
    let mut stat = unsafe { std::mem::zeroed::<libc::stat>() };
    if unsafe {
        libc::fstatat(
            parent_fd,
            name.as_ptr(),
            &mut stat,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(stat)
}

fn ensure_identity(stat: &libc::stat, device: u64, inode: u64) -> Result<()> {
    if stat.st_dev != device || stat.st_ino != inode {
        return Err(
            "external prefix directory was replaced or moved; refusing to delete it".into(),
        );
    }
    Ok(())
}

fn mount_id(fd: libc::c_int) -> Result<u64> {
    let info = fs::read_to_string(format!("/proc/self/fdinfo/{fd}"))?;
    let value = info
        .lines()
        .find_map(|line| line.strip_prefix("mnt_id:"))
        .ok_or("mount ID missing from file descriptor info")?
        .trim()
        .parse()?;
    Ok(value)
}

fn remove_directory_contents(fd: libc::c_int, expected_mount_id: u64) -> Result<()> {
    if mount_id(fd)? != expected_mount_id {
        return Err("refusing to traverse a mounted directory".into());
    }
    let duplicate = unsafe { libc::dup(fd) };
    if duplicate < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let stream = unsafe { libc::fdopendir(duplicate) };
    if stream.is_null() {
        let error = std::io::Error::last_os_error();
        unsafe {
            libc::close(duplicate);
        }
        return Err(error.into());
    }
    let stream = DirStream(stream);
    loop {
        unsafe {
            *libc::__errno_location() = 0;
        }
        let entry = unsafe { libc::readdir(stream.0) };
        if entry.is_null() {
            let error = unsafe { *libc::__errno_location() };
            if error != 0 {
                return Err(std::io::Error::from_raw_os_error(error).into());
            }
            return Ok(());
        }
        let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) };
        if name.to_bytes() == b"." || name.to_bytes() == b".." {
            continue;
        }
        remove_entry(fd, name, expected_mount_id)?;
    }
}

fn remove_entry(parent_fd: libc::c_int, name: &CStr, expected_mount_id: u64) -> Result<()> {
    for _ in 0..4 {
        match open_directory_at(parent_fd, name) {
            Ok(directory) => {
                let stat = stat_fd(directory.as_raw_fd())?;
                if mount_id(directory.as_raw_fd())? != expected_mount_id {
                    return Err("refusing to traverse a mounted directory".into());
                }
                let linked = stat_at(parent_fd, name)?;
                ensure_identity(&linked, stat.st_dev, stat.st_ino)?;
                remove_directory_contents(directory.as_raw_fd(), expected_mount_id)?;
                let current = stat_at(parent_fd, name)?;
                ensure_identity(&current, stat.st_dev, stat.st_ino)?;
                if unsafe { libc::unlinkat(parent_fd, name.as_ptr(), libc::AT_REMOVEDIR) } != 0 {
                    return Err(std::io::Error::last_os_error().into());
                }
                return Ok(());
            }
            Err(error) if error_is(error.as_ref(), libc::ENOENT) => return Ok(()),
            Err(error)
                if error_is(error.as_ref(), libc::ENOTDIR)
                    || error_is(error.as_ref(), libc::ELOOP) =>
            {
                let stat = match stat_at(parent_fd, name) {
                    Ok(stat) => stat,
                    Err(error) if error_is(error.as_ref(), libc::ENOENT) => return Ok(()),
                    Err(error) => return Err(error),
                };
                if stat.st_mode & libc::S_IFMT == libc::S_IFDIR {
                    continue;
                }
                if unsafe { libc::unlinkat(parent_fd, name.as_ptr(), 0) } != 0 {
                    let error = std::io::Error::last_os_error();
                    if error.kind() == std::io::ErrorKind::NotFound {
                        return Ok(());
                    }
                    return Err(error.into());
                }
                return Ok(());
            }
            Err(error) => return Err(error),
        }
    }
    Err("directory changed repeatedly while being removed".into())
}

fn error_is(error: &(dyn std::error::Error + 'static), code: libc::c_int) -> bool {
    error
        .downcast_ref::<std::io::Error>()
        .and_then(std::io::Error::raw_os_error)
        == Some(code)
}

struct DirStream(*mut libc::DIR);

impl Drop for DirStream {
    fn drop(&mut self) {
        unsafe {
            libc::closedir(self.0);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/paths.rs"]
mod tests;
