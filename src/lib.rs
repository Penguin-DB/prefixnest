use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

/// Clone a directory without falling back to an ordinary copy.
///
/// The destination must be a newly created, empty directory. GNU cp preserves
/// Wine's symlinks and permissions without following directory symlinks.
pub fn reflink_directory(source: &Path, destination: &Path) -> io::Result<()> {
    if !source.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "source is not a directory",
        ));
    }
    if !destination.is_dir() || fs::read_dir(destination)?.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "destination must be an empty directory",
        ));
    }
    let status = Command::new("cp")
        .args(["-a", "--reflink=always", "--"])
        .arg(source.join("."))
        .arg(destination)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "reflink copy failed ({status}); the source and destination must support reflinks on the same filesystem"
        )));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/reflink.rs"]
mod tests;
