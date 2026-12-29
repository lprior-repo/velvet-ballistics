use super::CliExitCode;

#[derive(Debug)]
pub(super) enum IpcServiceError {
    Ipc(vb_ipc::server::IpcServerError),
    Runtime(vb_runtime::RuntimeError),
    Storage(vb_storage::JournalError),
    ShutdownUnfinished,
}

pub(super) fn runtime_exit(error: &vb_runtime::RuntimeError) -> CliExitCode {
    use vb_runtime::RuntimeError as E;
    match error {
        E::JournalPoisoned
        | E::JournalFull { .. }
        | E::StorageJournalAppend { .. }
        | E::AdmissionHeaderPersistenceFailed { .. }
        | E::UnsupportedOperation {
            operation: "startup_journal_count_overflow" | "startup_journal_not_drained",
        } => CliExitCode::StorageError,
        E::UnsupportedDurabilityProfile { .. }
        | E::UnsupportedAsyncStrictAck
        | E::AdmissionCapabilityDenied { .. } => CliExitCode::ActionPolicyError,
        _ => CliExitCode::RuntimeFailed,
    }
}

impl IpcServiceError {
    pub(super) fn exit_code(&self) -> CliExitCode {
        match self {
            Self::Ipc(vb_ipc::server::IpcServerError::SubmissionFailed { source })
            | Self::Runtime(source) => runtime_exit(source),
            Self::Ipc(_) => CliExitCode::IpcError,
            Self::Storage(_) => CliExitCode::StorageError,
            Self::ShutdownUnfinished => CliExitCode::RuntimeFailed,
        }
    }
}

impl std::fmt::Display for IpcServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ipc(error) => write!(f, "IPC: {error}"),
            Self::Runtime(error) => write!(f, "runtime: {error}"),
            Self::Storage(error) => write!(f, "storage: {error}"),
            Self::ShutdownUnfinished => {
                f.write_str("the shutdown failed before every accepted command was finished")
            }
        }
    }
}

impl std::error::Error for IpcServiceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Ipc(error) => Some(error),
            Self::Runtime(error) => Some(error),
            Self::Storage(error) => Some(error),
            Self::ShutdownUnfinished => None,
        }
    }
}
