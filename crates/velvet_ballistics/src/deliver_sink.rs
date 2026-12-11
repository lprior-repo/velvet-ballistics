use std::ffi::OsString;
use std::fmt;
use std::fs::{File, OpenOptions, hard_link, remove_file, symlink_metadata};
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
    // Use symlink_metadata so dangling symlinks at the target path are also rejected.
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
    let temp_path = temporary_path(path)?;
    write_json_line_to_temp_file(&temp_path, value)?;
    persist_temp_file(&temp_path, path)
}

fn write_json_line_to_temp_file(path: &Path, value: &Value) -> Result<(), DeliverSinkError> {
    let mut file = create_new_file(path)?;
    let write_result = write_json_line_to_writer(&mut file, value)
        .and_then(|()| file.sync_all().map_err(to_io_error));
    match write_result {
        Ok(()) => Ok(()),
        Err(write_error) => match remove_file(path).map_err(to_io_error) {
            Ok(()) => Err(write_error),
            Err(cleanup_error) => Err(cleanup_error),
        },
    }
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

fn create_new_file(path: &Path) -> Result<File, DeliverSinkError> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| match error.kind() {
            io::ErrorKind::AlreadyExists => DeliverSinkError::ExistingFile,
            kind => DeliverSinkError::Io(kind),
        })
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
