use std::ffi::OsString;
use std::fmt;
use std::fs::{File, hard_link, remove_file, symlink_metadata};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;

const STDOUT_TARGET: &str = "stdout";
const FILE_SCHEME: &str = "file";
const WEBHOOK_SCHEME: &str = "webhook";
const MAX_PATH_BYTES: usize = 4096;
const MAX_STAGE_NAME_BYTES: usize = 255;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DeliverTarget {
    Stdout,
    NewFile(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeliverSinkError {
    MissingScheme,
    MissingFilePath,
    UnknownScheme,
    UnsupportedWebhook,
    RelativePath,
    MissingParent,
    Directory,
    BlockedPath,
    ExistingFile,
    OverlongPath,
    Io(io::ErrorKind),
}

impl fmt::Display for DeliverSinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingScheme => f.write_str("deliver target must be stdout or file:<path>"),
            Self::MissingFilePath => f.write_str("deliver file target is missing a path"),
            Self::UnknownScheme => f.write_str("deliver target scheme is unknown"),
            Self::UnsupportedWebhook => f.write_str("deliver webhook target is not supported yet"),
            Self::RelativePath => f.write_str("deliver file path must be absolute"),
            Self::MissingParent => f.write_str("deliver file parent directory is missing"),
            Self::Directory => f.write_str("deliver file target is a directory"),
            Self::BlockedPath => f.write_str("deliver file path uses a blocked system root"),
            Self::ExistingFile => f.write_str("deliver file target already exists"),
            Self::OverlongPath => f.write_str("deliver file path is too long"),
            Self::Io(kind) => write!(f, "deliver I/O failed: {kind:?}"),
        }
    }
}

pub(crate) fn parse_deliver_target(raw: &str) -> Result<DeliverTarget, DeliverSinkError> {
    if raw == STDOUT_TARGET {
        return Ok(DeliverTarget::Stdout);
    }

    let Some((scheme, value)) = raw.split_once(':') else {
        return Err(DeliverSinkError::MissingScheme);
    };
    match scheme {
        FILE_SCHEME => parse_file_target(value),
        WEBHOOK_SCHEME => Err(DeliverSinkError::UnsupportedWebhook),
        _ => Err(DeliverSinkError::UnknownScheme),
    }
}

pub(crate) fn write_json_line(
    target: &DeliverTarget,
    value: &Value,
) -> Result<(), DeliverSinkError> {
    match target {
        DeliverTarget::Stdout => write_json_line_to_writer(io::stdout().lock(), value),
        DeliverTarget::NewFile(path) => write_json_line_to_new_file(path, value),
    }
}

fn parse_file_target(value: &str) -> Result<DeliverTarget, DeliverSinkError> {
    if value.is_empty() {
        return Err(DeliverSinkError::MissingFilePath);
    }
    let path = PathBuf::from(value);
    validate_new_file_path(&path)?;
    Ok(DeliverTarget::NewFile(path))
}

fn validate_new_file_path(path: &Path) -> Result<(), DeliverSinkError> {
    if path.as_os_str().as_encoded_bytes().len() > MAX_PATH_BYTES {
        return Err(DeliverSinkError::OverlongPath);
    }
    if !path.is_absolute() {
        return Err(DeliverSinkError::RelativePath);
    }
    if is_blocked_root(path) {
        return Err(DeliverSinkError::BlockedPath);
    }
    if path.is_dir() {
        return Err(DeliverSinkError::Directory);
    }
    match symlink_metadata(path) {
        Ok(_) => return Err(DeliverSinkError::ExistingFile),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(to_io_error(error)),
    }
    validate_parent(path)
}

fn validate_parent(path: &Path) -> Result<(), DeliverSinkError> {
    let Some(parent) = path.parent() else {
        return Err(DeliverSinkError::MissingParent);
    };
    if !parent.is_dir() {
        return Err(DeliverSinkError::MissingParent);
    }
    let resolved = parent.canonicalize().map_err(to_io_error)?;
    if is_blocked_root(&resolved) {
        return Err(DeliverSinkError::BlockedPath);
    }
    Ok(())
}

fn is_blocked_root(path: &Path) -> bool {
    path.starts_with("/dev") || path.starts_with("/proc") || path.starts_with("/sys")
}

fn write_json_line_to_new_file(path: &Path, value: &Value) -> Result<(), DeliverSinkError> {
    validate_new_file_path(path)?;
    // A legacy stage has no ownership marker. Never reclaim an arbitrary
    // sibling (even a dangling symlink) based solely on its spelling.
    match symlink_metadata(temporary_path(path)?) {
        Ok(_) => return Err(DeliverSinkError::ExistingFile),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(to_io_error(error)),
    }
    let parent = path.parent().ok_or(DeliverSinkError::MissingParent)?;
    #[cfg(target_os = "linux")]
    if publish_anonymous(parent, path, value)? {
        return Ok(());
    }
    publish_named(parent, path, value)
}

fn write_stage(file: &mut File, value: &Value) -> Result<(), DeliverSinkError> {
    write_json_line_to_writer(&mut *file, value)?;
    file.sync_all().map_err(to_io_error)
}

// The kernel reclaims an unpublished inode on last close, even on SIGKILL.
#[cfg(target_os = "linux")]
fn anonymous_stage(parent: &Path) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags, open};
    let flags = OFlags::TMPFILE | OFlags::WRONLY | OFlags::CLOEXEC;
    Ok(open(parent, flags, Mode::RUSR | Mode::WUSR)?.into())
}

#[cfg(target_os = "linux")]
fn publish_anonymous(parent: &Path, path: &Path, value: &Value) -> Result<bool, DeliverSinkError> {
    use rustix::fs::{AtFlags, CWD, linkat};
    use rustix::io::Errno;
    let mut file = match anonymous_stage(parent) {
        Ok(file) => file,
        Err(error) => match Errno::from_io_error(&error) {
            Some(Errno::OPNOTSUPP | Errno::ISDIR | Errno::NOENT | Errno::INVAL) => {
                return Ok(false);
            }
            _ => return Err(to_io_error(error)),
        },
    };
    write_stage(&mut file, value)?;
    match linkat(&file, "", CWD, path, AtFlags::EMPTY_PATH) {
        Ok(()) => Ok(true),
        Err(Errno::EXIST) => Err(DeliverSinkError::ExistingFile),
        // Older kernels may not permit unprivileged AT_EMPTY_PATH.
        Err(Errno::PERM | Errno::NOENT | Errno::INVAL | Errno::OPNOTSUPP) => Ok(false),
        Err(error) => Err(to_io_error(error.into())),
    }
}

// On filesystems without anonymous publication, random exclusive siblings
// prevent an interrupted delivery from reserving the destination forever.
fn publish_named(parent: &Path, path: &Path, value: &Value) -> Result<(), DeliverSinkError> {
    let mut stage = tempfile::Builder::new()
        .prefix(".vb-deliver-")
        .tempfile_in(parent)
        .map_err(to_io_error)?;
    write_stage(stage.as_file_mut(), value)?;
    let (_file, owned) = stage.keep().map_err(|error| to_io_error(error.error))?;
    persist_temp_file(&owned, path)
}

fn persist_temp_file(temp_path: &Path, path: &Path) -> Result<(), DeliverSinkError> {
    match hard_link(temp_path, path) {
        Ok(()) => remove_file(temp_path).map_err(to_io_error),
        Err(error) => {
            let delivery_error = match error.kind() {
                io::ErrorKind::AlreadyExists => DeliverSinkError::ExistingFile,
                kind => DeliverSinkError::Io(kind),
            };
            match remove_file(temp_path).map_err(to_io_error) {
                Ok(()) => Err(delivery_error),
                Err(cleanup_error) => Err(cleanup_error),
            }
        }
    }
}

fn temporary_path(path: &Path) -> Result<PathBuf, DeliverSinkError> {
    let Some(parent) = path.parent() else {
        return Err(DeliverSinkError::MissingParent);
    };
    let Some(file_name) = path.file_name() else {
        return Err(DeliverSinkError::MissingFilePath);
    };
    let mut temp_name = OsString::from(".");
    temp_name.push(file_name);
    temp_name.push(".tmp");
    if temp_name.as_encoded_bytes().len() > MAX_STAGE_NAME_BYTES {
        temp_name = format!(
            ".{}.tmp",
            blake3::hash(file_name.as_encoded_bytes()).to_hex()
        )
        .into();
    }
    Ok(parent.join(temp_name))
}

fn write_json_line_to_writer<W: Write>(
    mut writer: W,
    value: &Value,
) -> Result<(), DeliverSinkError> {
    serde_json::to_writer(&mut writer, value).map_err(|error| {
        error.io_error_kind().map_or(
            DeliverSinkError::Io(io::ErrorKind::InvalidData),
            DeliverSinkError::Io,
        )
    })?;
    writer.write_all(b"\n").map_err(to_io_error)?;
    writer.flush().map_err(to_io_error)
}

fn to_io_error(error: io::Error) -> DeliverSinkError {
    DeliverSinkError::Io(error.kind())
}

#[cfg(test)]
#[path = "deliver_sink/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "deliver_sink/boundary_tests.rs"]
mod boundary_tests;
