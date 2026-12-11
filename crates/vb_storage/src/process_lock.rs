#![forbid(unsafe_code)]
//! Exclusive process lock using POSIX flock.
//!
//! Prevents dual writers from corrupting the Fjall LSM-tree by acquiring an
//! exclusive advisory lock on `<db_path>/.process.lock`.  The lock is released
//! automatically when the file descriptor is closed (on Drop or process exit).

use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

use rustix::fs::{FlockOperation, Mode, OFlags};

use crate::error::JournalError;

/// Name of the lock file placed inside the database directory.
const LOCK_FILENAME: &str = ".process.lock";

/// Exclusive flock guard.  Dropping this struct closes the underlying file
/// descriptor, which releases the lock automatically.
pub(crate) struct ProcessLock {
    _file: File,
    _path: PathBuf,
}

impl ProcessLock {
    /// Acquires an exclusive flock on `<db_path>/.process.lock`.
    ///
    /// Opens the lock file with `O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK` and
    /// verifies it is a regular file so symlinks or special files at
    /// `.process.lock` cannot be truncated, overwritten, or block open.
    ///
    /// On contention (EWOULDBLOCK) returns `JournalError::ProcessLockHeld`
    /// with the holder PID if it can be read from the lock file.
    /// On other I/O failures returns `JournalError::ProcessLockIo`.
    pub(crate) fn acquire(db_path: &Path) -> Result<Self, JournalError> {
        let lock_path = db_path.join(LOCK_FILENAME);

        let mut file =
            open_lock_file(&lock_path).map_err(|source| JournalError::ProcessLockIo {
                path: lock_path.clone().into_boxed_path(),
                source,
            })?;

        // Try a non-blocking exclusive flock first so we can provide a
        // descriptive error on contention.
        let exclusive_nb = rustix::fs::flock(&file, FlockOperation::NonBlockingLockExclusive);

        match exclusive_nb {
            Ok(()) => {
                // Write our own PID into the lock file so a later contender
                // can report who holds the lock.
                let pid = std::process::id();
                write_best_effort_holder_pid(&mut file, pid);

                Ok(Self {
                    _file: file,
                    _path: lock_path,
                })
            }
            Err(errno) => {
                // On Linux EWOULDBLOCK == EAGAIN, so just match WOULDBLOCK.
                #[cfg(target_os = "linux")]
                let would_block = matches!(errno, rustix::io::Errno::WOULDBLOCK);
                #[cfg(not(target_os = "linux"))]
                let would_block = matches!(
                    errno,
                    rustix::io::Errno::WOULDBLOCK | rustix::io::Errno::AGAIN
                );

                if would_block {
                    let holder_pid = read_holder_pid(&file);
                    Err(JournalError::ProcessLockHeld {
                        path: lock_path.into_boxed_path(),
                        source: errno,
                        holder_pid,
                    })
                } else {
                    Err(JournalError::ProcessLockIo {
                        path: lock_path.into_boxed_path(),
                        source: errno.into(),
                    })
                }
            }
        }
    }
}

/// Opens `.process.lock` without following symlinks and verifies it is a regular file.
fn open_lock_file(lock_path: &Path) -> std::io::Result<File> {
    let fd = rustix::fs::open(
        lock_path,
        OFlags::RDWR | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::RUSR | Mode::WUSR,
    )
    .map_err(std::io::Error::from)?;
    let file = File::from(fd);
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "process lock path must be a regular file",
        ));
    }
    Ok(file)
}

/// Best-effort read of the PID stored in the lock file by the current holder.
fn read_holder_pid(file: &File) -> Option<u32> {
    let mut buf = String::new();
    // Shadow to obtain &mut for Read+Seek traits (File does not impl Copy).
    let mut file = file;
    if file.rewind().is_err() {
        return None;
    }
    if file.take(64).read_to_string(&mut buf).is_err() {
        return None;
    }
    buf.trim().parse::<u32>().ok()
}

fn write_best_effort_holder_pid(file: &mut File, pid: u32) {
    // PID metadata is diagnostic only; the flock itself is the authority.
    let _metadata_write_failed = file
        .set_len(0)
        .and_then(|()| file.rewind())
        .and_then(|()| write!(file, "{pid}"))
        .is_err();
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn acquire_rejects_symlink_to_existing_file_without_truncating_target() -> TestResult {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("victim.txt");
        let sentinel = b"do-not-truncate";
        std::fs::write(&target, sentinel)?;

        let lock_path = dir.path().join(LOCK_FILENAME);
        std::os::unix::fs::symlink(&target, &lock_path)?;

        let result = ProcessLock::acquire(dir.path());
        if !matches!(result, Err(JournalError::ProcessLockIo { .. })) {
            return Err("expected ProcessLockIo when .process.lock is a symlink".into());
        }

        let after = std::fs::read(&target)?;
        if after.as_slice() != sentinel {
            return Err("symlink target was modified by ProcessLock::acquire".into());
        }
        Ok(())
    }

    #[test]
    fn acquire_rejects_dangling_symlink_without_creating_target() -> TestResult {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("nonexistent_target.txt");
        let lock_path = dir.path().join(LOCK_FILENAME);
        std::os::unix::fs::symlink(&target, &lock_path)?;

        let result = ProcessLock::acquire(dir.path());
        if !matches!(result, Err(JournalError::ProcessLockIo { .. })) {
            return Err("expected ProcessLockIo for dangling symlink".into());
        }
        if target.exists() {
            return Err("dangling symlink target must not be created".into());
        }
        Ok(())
    }

    #[test]
    fn acquire_rejects_directory_at_lock_path() -> TestResult {
        let dir = tempfile::tempdir()?;
        let lock_path = dir.path().join(LOCK_FILENAME);
        std::fs::create_dir(&lock_path)?;

        let result = ProcessLock::acquire(dir.path());
        if !matches!(result, Err(JournalError::ProcessLockIo { .. })) {
            return Err("expected ProcessLockIo when .process.lock is a directory".into());
        }
        Ok(())
    }

    #[test]
    fn acquire_reclaims_stale_lock_file_and_overwrites_stale_pid() -> TestResult {
        let dir = tempfile::tempdir()?;
        let lock_path = dir.path().join(LOCK_FILENAME);
        std::fs::write(&lock_path, "999999999\n")?;

        let _guard = ProcessLock::acquire(dir.path())?;
        let contents = std::fs::read_to_string(&lock_path)?;
        let expected = std::process::id().to_string();
        if contents.trim() != expected {
            return Err(format!(
                "expected lock file PID to be updated to {expected}, got {contents:?}"
            )
            .into());
        }
        Ok(())
    }

    #[test]
    fn acquire_reports_holder_pid_on_contention() -> TestResult {
        let dir = tempfile::tempdir()?;
        let _guard = ProcessLock::acquire(dir.path())?;

        match ProcessLock::acquire(dir.path()) {
            Err(JournalError::ProcessLockHeld { holder_pid, .. }) => {
                if holder_pid != Some(std::process::id()) {
                    return Err(format!(
                        "expected holder_pid Some({}), got {holder_pid:?}",
                        std::process::id()
                    )
                    .into());
                }
                Ok(())
            }
            Ok(_) => Err("expected second acquire to fail with ProcessLockHeld".into()),
            Err(other) => Err(format!("expected ProcessLockHeld, got {other:?}").into()),
        }
    }
}
