#![forbid(unsafe_code)]

use std::process::ExitCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
#[allow(dead_code)]
pub(crate) enum CliExitCode {
    Success = 0,
    RuntimeFailed = 1,
    ValidationFailed = 2,
    CompileFailed = 3,
    VerificationFailed = 4,
    StorageError = 5,
    IpcError = 6,
    ActionPolicyError = 7,
    ReplayDivergence = 8,
    LifecycleError = 9,
}

impl From<CliExitCode> for ExitCode {
    fn from(code: CliExitCode) -> Self {
        ExitCode::from(u8::from(code))
    }
}

impl From<CliExitCode> for u8 {
    fn from(code: CliExitCode) -> Self {
        match code {
            CliExitCode::Success => 0,
            CliExitCode::RuntimeFailed => 1,
            CliExitCode::ValidationFailed => 2,
            CliExitCode::CompileFailed => 3,
            CliExitCode::VerificationFailed => 4,
            CliExitCode::StorageError => 5,
            CliExitCode::IpcError => 6,
            CliExitCode::ActionPolicyError => 7,
            CliExitCode::ReplayDivergence => 8,
            CliExitCode::LifecycleError => 9,
        }
    }
}

impl CliExitCode {
    pub(crate) const ALL: [CliExitCode; 10] = [
        CliExitCode::Success,
        CliExitCode::RuntimeFailed,
        CliExitCode::ValidationFailed,
        CliExitCode::CompileFailed,
        CliExitCode::VerificationFailed,
        CliExitCode::StorageError,
        CliExitCode::IpcError,
        CliExitCode::ActionPolicyError,
        CliExitCode::ReplayDivergence,
        CliExitCode::LifecycleError,
    ];

    pub(crate) fn description(self) -> &'static str {
        match self {
            CliExitCode::Success => "success",
            CliExitCode::RuntimeFailed => "runtime failed",
            CliExitCode::ValidationFailed => "validation failed",
            CliExitCode::CompileFailed => "compile failed",
            CliExitCode::VerificationFailed => "verification failed",
            CliExitCode::StorageError => "storage error",
            CliExitCode::IpcError => "ipc error",
            CliExitCode::ActionPolicyError => "action policy error",
            CliExitCode::ReplayDivergence => "replay divergence",
            CliExitCode::LifecycleError => "lifecycle error",
        }
    }
}

impl From<vb_core::errors::CoreError> for CliExitCode {
    fn from(err: vb_core::errors::CoreError) -> Self {
        let _ = err;
        CliExitCode::RuntimeFailed
    }
}

impl From<vb_storage::error::JournalError> for CliExitCode {
    fn from(err: vb_storage::error::JournalError) -> Self {
        let _ = err;
        CliExitCode::StorageError
    }
}

#[cfg(test)]
mod tests {
    use super::CliExitCode;
    use std::process::ExitCode;

    #[test]
    fn discriminant_values_match_spec() {
        assert_eq!(u8::from(CliExitCode::Success), 0);
        assert_eq!(u8::from(CliExitCode::RuntimeFailed), 1);
        assert_eq!(u8::from(CliExitCode::ValidationFailed), 2);
        assert_eq!(u8::from(CliExitCode::CompileFailed), 3);
        assert_eq!(u8::from(CliExitCode::VerificationFailed), 4);
        assert_eq!(u8::from(CliExitCode::StorageError), 5);
        assert_eq!(u8::from(CliExitCode::IpcError), 6);
        assert_eq!(u8::from(CliExitCode::ActionPolicyError), 7);
        assert_eq!(u8::from(CliExitCode::ReplayDivergence), 8);
        assert_eq!(u8::from(CliExitCode::LifecycleError), 9);
    }

    #[test]
    fn from_cli_exit_code_to_exit_code() {
        assert_eq!(ExitCode::from(CliExitCode::Success), ExitCode::SUCCESS);
        assert_eq!(
            ExitCode::from(CliExitCode::RuntimeFailed),
            ExitCode::from(1u8)
        );
        assert_eq!(
            ExitCode::from(CliExitCode::ValidationFailed),
            ExitCode::from(2u8)
        );
        assert_eq!(
            ExitCode::from(CliExitCode::CompileFailed),
            ExitCode::from(3u8)
        );
        assert_eq!(
            ExitCode::from(CliExitCode::VerificationFailed),
            ExitCode::from(4u8)
        );
        assert_eq!(
            ExitCode::from(CliExitCode::StorageError),
            ExitCode::from(5u8)
        );
        assert_eq!(ExitCode::from(CliExitCode::IpcError), ExitCode::from(6u8));
        assert_eq!(
            ExitCode::from(CliExitCode::ActionPolicyError),
            ExitCode::from(7u8)
        );
        assert_eq!(
            ExitCode::from(CliExitCode::ReplayDivergence),
            ExitCode::from(8u8)
        );
        assert_eq!(
            ExitCode::from(CliExitCode::LifecycleError),
            ExitCode::from(9u8)
        );
    }

    #[test]
    fn all_const_covers_zero_through_nine_in_order() {
        let values: Vec<u8> = CliExitCode::ALL
            .iter()
            .map(|code| u8::from(*code))
            .collect();
        assert_eq!(values, vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    }

    #[test]
    fn from_core_error_maps_to_runtime_failed() {
        let err = vb_core::errors::CoreError::InvalidProgramCounter {
            step: vb_core::StepIdx::ZERO,
        };
        assert_eq!(CliExitCode::from(err), CliExitCode::RuntimeFailed);
    }

    #[test]
    fn from_journal_error_maps_to_storage_error() {
        let err = vb_storage::error::JournalError::KeyCapacity;
        assert_eq!(CliExitCode::from(err), CliExitCode::StorageError);
    }

    #[test]
    fn all_variants_are_distinct() {
        let values: [u8; 10] = [
            u8::from(CliExitCode::Success),
            u8::from(CliExitCode::ValidationFailed),
            u8::from(CliExitCode::VerificationFailed),
            u8::from(CliExitCode::CompileFailed),
            u8::from(CliExitCode::RuntimeFailed),
            u8::from(CliExitCode::StorageError),
            u8::from(CliExitCode::IpcError),
            u8::from(CliExitCode::ActionPolicyError),
            u8::from(CliExitCode::ReplayDivergence),
            u8::from(CliExitCode::LifecycleError),
        ];
        let mut sorted: Vec<u8> = values.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), values.len(), "duplicate discriminant found");
    }

    #[test]
    fn all_variants_are_public_range_0_to_9() {
        let values: [u8; 10] = [
            u8::from(CliExitCode::Success),
            u8::from(CliExitCode::ValidationFailed),
            u8::from(CliExitCode::VerificationFailed),
            u8::from(CliExitCode::CompileFailed),
            u8::from(CliExitCode::RuntimeFailed),
            u8::from(CliExitCode::StorageError),
            u8::from(CliExitCode::IpcError),
            u8::from(CliExitCode::ActionPolicyError),
            u8::from(CliExitCode::ReplayDivergence),
            u8::from(CliExitCode::LifecycleError),
        ];

        assert!(values.iter().all(|value| *value <= 9));
    }
}
