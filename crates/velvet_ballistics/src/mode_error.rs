#![forbid(unsafe_code)]

use std::fmt;
use std::path::PathBuf;

use crate::exit_code::CliExitCode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ModeError {
    InvalidMode,
    StorageInitFailed { path: PathBuf, cause: String },
    RuntimeInitFailed { cause: String },
    UiInitFailed { cause: String },
    PureCommandStorageAccessAttempted { command: String },
}

impl From<ModeError> for CliExitCode {
    fn from(error: ModeError) -> Self {
        match error {
            ModeError::InvalidMode => CliExitCode::ValidationFailed,
            ModeError::StorageInitFailed { .. } => CliExitCode::StorageError,
            ModeError::RuntimeInitFailed { .. } => CliExitCode::RuntimeFailed,
            ModeError::UiInitFailed { .. } => CliExitCode::ActionPolicyError,
            ModeError::PureCommandStorageAccessAttempted { .. } => CliExitCode::StorageError,
        }
    }
}

impl fmt::Display for ModeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModeError::InvalidMode => write!(f, "invalid command mode"),
            ModeError::StorageInitFailed { path, cause } => {
                write!(f, "storage init failed at {}: {cause}", path.display())
            }
            ModeError::RuntimeInitFailed { cause } => write!(f, "runtime init failed: {cause}"),
            ModeError::UiInitFailed { cause } => write!(f, "ui init failed: {cause}"),
            ModeError::PureCommandStorageAccessAttempted { command } => {
                write!(f, "pure command attempted storage access: {command}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn dummy_path() -> PathBuf {
        PathBuf::from("/tmp/test.wf")
    }

    #[test]
    fn mode_error_display_invalid_mode() {
        assert_eq!(ModeError::InvalidMode.to_string(), "invalid command mode");
    }

    #[test]
    fn mode_error_display_storage_init_failed() {
        let err = ModeError::StorageInitFailed {
            path: PathBuf::from("/tmp/db"),
            cause: "disk full".into(),
        };
        assert_eq!(err.to_string(), "storage init failed at /tmp/db: disk full");
    }

    #[test]
    fn mode_error_display_runtime_init_failed() {
        let err = ModeError::RuntimeInitFailed {
            cause: "no shards".into(),
        };
        assert_eq!(err.to_string(), "runtime init failed: no shards");
    }

    #[test]
    fn mode_error_display_pure_command_storage_access() {
        let err = ModeError::PureCommandStorageAccessAttempted {
            command: "validate".into(),
        };
        assert_eq!(
            err.to_string(),
            "pure command attempted storage access: validate"
        );
    }

    #[test]
    fn mode_error_converts_to_cli_exit_code_invalid_mode() {
        let code: CliExitCode = ModeError::InvalidMode.into();
        assert_eq!(code, CliExitCode::ValidationFailed);
    }

    #[test]
    fn mode_error_converts_to_cli_exit_code_storage_init_failed() {
        let err = ModeError::StorageInitFailed {
            path: dummy_path(),
            cause: "err".into(),
        };
        let code: CliExitCode = err.into();
        assert_eq!(code, CliExitCode::StorageError);
    }

    #[test]
    fn mode_error_converts_to_cli_exit_code_runtime_init_failed() {
        let err = ModeError::RuntimeInitFailed {
            cause: "err".into(),
        };
        let code: CliExitCode = err.into();
        assert_eq!(code, CliExitCode::RuntimeFailed);
    }

    #[test]
    fn mode_error_converts_to_cli_exit_code_ui_init_failed() {
        let err = ModeError::UiInitFailed {
            cause: "err".into(),
        };
        let code: CliExitCode = err.into();
        assert_eq!(code, CliExitCode::ActionPolicyError);
    }

    #[test]
    fn mode_error_converts_to_cli_exit_code_pure_command_storage_access() {
        let err = ModeError::PureCommandStorageAccessAttempted {
            command: "validate".into(),
        };
        let code: CliExitCode = err.into();
        assert_eq!(code, CliExitCode::StorageError);
    }
}
