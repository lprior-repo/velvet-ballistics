//   crates/velvet_ballistics/src/exit_code.rs:1-86
//     exit_code.rs:74-79 and exit_code.rs:81-86 reference the extern
//   - The `#[cfg(test)] mod tests` block at exit_code.rs:88-205 is
// DRIFT POLICY: This file MUST be regenerated from
// `crates/velvet_ballistics/src/exit_code.rs:1-86` whenever production changes.
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

// Production `crates/vb_core/src/ids/mod.rs:49` declares
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepIdx;

// Production `crates/vb_core/src/errors.rs:104` declares a 24-variant
// exit_code.rs:75-78` ignores the input via `let _ = err;` (it
// `StepIdx` field type — production test code at exit_code.rs:156-157
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    // Production variant referenced by `exit_code.rs:156-157`
    InvalidProgramCounter,
}

// Production `crates/vb_storage/src/error/mod.rs:19` declares an
// `From<JournalError> impl at exit_code.rs:82-85` ignores the input
// code at exit_code.rs:164 references this variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JournalError {
    // Production variant referenced by `exit_code.rs:164`
    KeyCapacity,
}

// Production `crates/velvet_ballistics/src/exit_code.rs:3` — use ExitCode
use std::process::ExitCode;

// Production `crates/velvet_ballistics/src/exit_code.rs:5-19` — `CliExitCode` enum
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CliExitCode {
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

// Production `crates/velvet_ballistics/src/exit_code.rs:21-25` —
impl From<CliExitCode> for ExitCode {
    fn from(code: CliExitCode) -> Self {
        ExitCode::from(u8::from(code))
    }
}

// Production `crates/velvet_ballistics/src/exit_code.rs:27-42` —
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

// Production `crates/velvet_ballistics/src/exit_code.rs:44-73` —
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

// SUBSTITUTED: Production `crates/velvet_ballistics/src/exit_code.rs:74-79` —
impl From<CoreError> for CliExitCode {
    fn from(err: CoreError) -> Self {
        let _ = err;
        CliExitCode::RuntimeFailed
    }
}

// SUBSTITUTED: Production `crates/velvet_ballistics/src/exit_code.rs:81-86` —
impl From<JournalError> for CliExitCode {
    fn from(err: JournalError) -> Self {
        let _ = err;
        CliExitCode::StorageError
    }
}

// REMOVED: Production `crates/velvet_ballistics/src/exit_code.rs:88-205` —
