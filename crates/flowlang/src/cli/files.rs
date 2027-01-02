//! Hostile filesystem input and whole-artifact replacement.

use std::{
    fs::{self, File},
    io::{self, Read as _, Write},
    path::Path,
};

/// Largest input accepted before the phase responsible for the file sees it.
/// Individual source and contract limits remain the phases' responsibility.
pub(crate) const MAX_FILE_BYTES: u64 = 16 * 1_024 * 1_024;

pub(crate) fn read(path: &Path) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let length = file.metadata()?.len();
    if length > MAX_FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "input file exceeds the command limit",
        ));
    }
    let capacity = usize::try_from(length)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "input file is too large"))?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(capacity)
        .map_err(|_| io::Error::new(io::ErrorKind::OutOfMemory, "cannot allocate input buffer"))?;
    file.take(MAX_FILE_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() > usize::try_from(MAX_FILE_BYTES).unwrap_or(usize::MAX) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "input file grew beyond the command limit",
        ));
    }
    Ok(bytes)
}

/// Write and sync a sibling temporary file, then rename it over `destination`.
/// Any error removes the temporary file and leaves the old destination untouched.
pub(crate) fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "artifact has no file name"))?;
    let mut temporary_name = std::ffi::OsString::from(".");
    temporary_name.push(name);
    temporary_name.push(".flow-tmp");
    let temporary = parent.join(temporary_name);
    let result = write_temporary(&temporary, bytes).and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        drop(fs::remove_file(&temporary));
    }
    result
}

fn write_temporary(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    let mut file = match options.open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            fs::remove_file(path)?;
            options.open(path)?
        }
        Err(error) => return Err(error),
    };
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use std::{fs, io};

    use super::{MAX_FILE_BYTES, read, replace};

    #[test]
    fn reads_bytes_and_refuses_an_oversized_file() {
        assert!(check_reads().is_ok_and(|passed| passed));
    }

    fn check_reads() -> io::Result<bool> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("input");
        fs::write(&path, b"abc")?;
        let read_ok = read(&path)? == b"abc";
        let file = fs::File::create(&path)?;
        file.set_len(MAX_FILE_BYTES.saturating_add(1))?;
        let oversized_refused =
            read(&path).err().map(|error| error.kind()) == Some(io::ErrorKind::InvalidData);
        Ok(read_ok && oversized_refused)
    }

    #[test]
    fn replacement_is_complete_and_removes_a_stale_temporary_file() {
        assert!(check_replacement().is_ok_and(|passed| passed));
    }

    fn check_replacement() -> io::Result<bool> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("artifact");
        let temporary = directory.path().join(".artifact.flow-tmp");
        fs::write(&path, b"old")?;
        fs::write(&temporary, b"stale")?;
        replace(&path, b"new")?;
        Ok(fs::read(&path)? == b"new" && !temporary.exists())
    }

    #[test]
    fn failed_replacement_preserves_the_old_artifact() {
        assert!(check_failed_replacement().is_ok_and(|passed| passed));
    }

    fn check_failed_replacement() -> io::Result<bool> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("artifact");
        fs::write(&path, b"old")?;
        fs::create_dir(directory.path().join(".artifact.flow-tmp"))?;
        let refused = replace(&path, b"new").is_err();
        Ok(refused && fs::read(&path)? == b"old")
    }
}
