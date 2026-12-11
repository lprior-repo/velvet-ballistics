//! Module: file_io

use std::io::Read;
use std::process::ExitCode;

use crate::args::OutputFormat;
use crate::exit_code::CliExitCode;

/// Upper bound on CLI input file reads (16 MiB) to prevent OOM on huge or special files.
pub(crate) const MAX_CLI_FILE_BYTES: usize = 16_777_216;

#[derive(Debug)]
enum ReadFileError {
    Io(std::io::Error),
    TooLarge { max_bytes: usize },
}

fn read_bounded_bytes(path: &std::path::Path, max_bytes: usize) -> Result<Vec<u8>, ReadFileError> {
    let file = std::fs::File::open(path).map_err(ReadFileError::Io)?;
    let max_u64 = u64::try_from(max_bytes).unwrap_or(u64::MAX);
    if let Ok(meta) = file.metadata()
        && meta.is_file()
        && meta.len() > max_u64
    {
        return Err(ReadFileError::TooLarge { max_bytes });
    }
    let cap = max_u64.saturating_add(1);
    let mut bytes = Vec::new();
    file.take(cap)
        .read_to_end(&mut bytes)
        .map_err(ReadFileError::Io)?;
    if bytes.len() > max_bytes {
        return Err(ReadFileError::TooLarge { max_bytes });
    }
    Ok(bytes)
}

// --- Helpers for reading files and printing errors ---

pub(crate) fn read_file(
    path: &std::path::Path,
    output: OutputFormat,
    exit_code: CliExitCode,
) -> Result<Vec<u8>, ExitCode> {
    read_file_bounded(path, MAX_CLI_FILE_BYTES, output, exit_code)
}

pub(crate) fn read_file_bounded(
    path: &std::path::Path,
    max_bytes: usize,
    output: OutputFormat,
    exit_code: CliExitCode,
) -> Result<Vec<u8>, ExitCode> {
    match read_bounded_bytes(path, max_bytes) {
        Ok(bytes) => Ok(bytes),
        Err(ReadFileError::Io(e)) => {
            let message = format!(
                "error reading {}: {}: {e}",
                path.display(),
                io_error_kind(&e)
            );
            write_failure_message(&message, output, exit_code);
            Err(exit_code.into())
        }
        Err(ReadFileError::TooLarge { max_bytes }) => {
            let message = format!(
                "error reading {}: file_too_large: exceeds maximum allowed size of {max_bytes} bytes",
                path.display()
            );
            write_failure_message(&message, output, exit_code);
            Err(exit_code.into())
        }
    }
}

fn is_filesystem_loop(error: &std::io::Error) -> bool {
    // `std::io::ErrorKind::FilesystemLoop` is still unstable (`io_error_more`, #86442).
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        #[cfg(any(target_arch = "mips", target_arch = "mips64"))]
        const ELOOP: i32 = 90;
        #[cfg(any(target_arch = "sparc", target_arch = "sparc64"))]
        const ELOOP: i32 = 62;
        #[cfg(not(any(
            target_arch = "mips",
            target_arch = "mips64",
            target_arch = "sparc",
            target_arch = "sparc64",
        )))]
        const ELOOP: i32 = 40;
        error.raw_os_error() == Some(ELOOP)
    }
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly",
    ))]
    {
        error.raw_os_error() == Some(62)
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly",
    )))]
    {
        let _ = error;
        false
    }
}

/// Stable machine-readable kind for an IO error, ahead of the OS detail.
pub(crate) fn io_error_kind(error: &std::io::Error) -> &'static str {
    match error.kind() {
        std::io::ErrorKind::NotFound => "file_not_found",
        std::io::ErrorKind::IsADirectory => "is_directory",
        std::io::ErrorKind::PermissionDenied => "permission_denied",
        _ if is_filesystem_loop(error) => "too_many_symlinks",
        _ => "io_error",
    }
}

pub(crate) fn write_failure_message(message: &str, output: OutputFormat, exit_code: CliExitCode) {
    if output == OutputFormat::Text {
        errln!("{message}");
    } else {
        write_diagnostic_message_stderr(message, exit_code, output);
    }
}

fn write_diagnostic_message_stderr(message: &str, exit_code: CliExitCode, output: OutputFormat) {
    crate::output::write_failure_message(message, output, exit_code);
}

pub(crate) fn parse_run_id(raw: &str, output: OutputFormat) -> Result<vb_core::RunId, ExitCode> {
    match raw.parse::<u64>() {
        Ok(id) => {
            if id == 0 {
                write_failure_message(
                    &format!("invalid run_id '{raw}': run_id must be non-zero"),
                    output,
                    CliExitCode::ValidationFailed,
                );
                return Err(CliExitCode::ValidationFailed.into());
            }
            Ok(vb_core::RunId::new(id))
        }
        Err(e) => {
            write_failure_message(
                &format!("invalid run_id '{raw}': {e}"),
                output,
                CliExitCode::ValidationFailed,
            );
            Err(CliExitCode::ValidationFailed.into())
        }
    }
}

/// Rejects read commands aimed at a database directory that does not exist.
///
/// Opening a missing path would silently create an empty journal and report
/// "no events found", hiding a typo'd `--db`. Writer commands (submit, run,
/// ipc-serve) must keep creating, so they do not use this guard.
pub(crate) fn check_journal_dir(
    db: &std::path::Path,
    output: OutputFormat,
) -> Result<(), ExitCode> {
    if db.exists() {
        return Ok(());
    }
    let msg = format!("journal directory does not exist: {}", db.display());
    if output != OutputFormat::Text {
        write_failure_message(&msg, output, CliExitCode::StorageError);
    } else {
        errln!("{msg}");
    }
    Err(CliExitCode::StorageError.into())
}

pub(crate) fn report_storage_open_error(
    e: &vb_storage::JournalError,
    db: &std::path::Path,
    output: OutputFormat,
) {
    let message = format!("error opening journal at {}: {e}", db.display());
    if output != OutputFormat::Text {
        write_failure_message(&message, output, CliExitCode::StorageError);
    } else {
        errln!("{message}");
    }
}

pub(crate) fn read_journal_events(
    run_id: &str,
    db: &std::path::Path,
    output: OutputFormat,
) -> Result<Vec<vb_storage::JournalEvent>, ExitCode> {
    let rid = parse_run_id(run_id, output)?;
    if !db.exists() {
        let msg = format!("journal directory does not exist: {}", db.display());
        if output != OutputFormat::Text {
            write_failure_message(&msg, output, CliExitCode::StorageError);
        } else {
            errln!("{msg}");
        }
        return Err(CliExitCode::StorageError.into());
    }
    let journal = vb_storage::FjallJournal::open(db, None).map_err(|e| -> ExitCode {
        report_storage_open_error(&e, db, output);
        CliExitCode::StorageError.into()
    })?;
    journal.events_for_run(rid).map_err(|e| {
        if output != OutputFormat::Text {
            write_failure_message(
                &format!("error reading run {run_id}: {e}"),
                output,
                CliExitCode::StorageError,
            );
        } else {
            errln!("error reading run {run_id}: {e}");
        }
        CliExitCode::StorageError.into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn read_bounded_bytes_allows_exact_limit() -> TestResult {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("exact.bin");
        std::fs::write(&path, b"12345")?;
        let bytes = read_bounded_bytes(&path, 5).map_err(|e| format!("{e:?}"))?;
        assert_eq!(bytes, b"12345");
        Ok(())
    }

    #[test]
    fn read_bounded_bytes_rejects_oversized_file() -> TestResult {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("too_big.bin");
        std::fs::write(&path, b"123456")?;
        assert!(matches!(
            read_bounded_bytes(&path, 5),
            Err(ReadFileError::TooLarge { max_bytes: 5 })
        ));
        Ok(())
    }

    #[test]
    fn read_bounded_bytes_reports_directory_error() -> TestResult {
        let dir = tempfile::tempdir()?;
        match read_bounded_bytes(dir.path(), 64) {
            Err(ReadFileError::Io(err)) => {
                assert_eq!(io_error_kind(&err), "is_directory");
                Ok(())
            }
            other => Err(format!("expected IsADirectory IO error, got {other:?}").into()),
        }
    }

    #[cfg(unix)]
    #[test]
    fn io_error_kind_detects_symlink_loop() -> TestResult {
        let dir = tempfile::tempdir()?;
        let link_a = dir.path().join("a");
        let link_b = dir.path().join("b");
        std::os::unix::fs::symlink(&link_b, &link_a)?;
        std::os::unix::fs::symlink(&link_a, &link_b)?;
        match read_bounded_bytes(&link_a, 64) {
            Err(ReadFileError::Io(err)) => {
                assert_eq!(io_error_kind(&err), "too_many_symlinks");
                Ok(())
            }
            other => Err(format!("expected symlink loop IO error, got {other:?}").into()),
        }
    }
}
