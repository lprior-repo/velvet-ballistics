#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[verifier::external]
#[path = "production_inner/_exit_code_production.rs"]
pub mod production_exit_code;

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

#[verifier::external]
pub fn cli_exit_code_to_u8(code: CliExitCode) -> u8 {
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

#[verifier::external]
pub fn core_error_to_cli_exit_code(err: production_exit_code::CoreError) -> CliExitCode {
    let _ = err;
    CliExitCode::RuntimeFailed
}

#[verifier::external]
pub fn journal_error_to_cli_exit_code(err: production_exit_code::JournalError) -> CliExitCode {
    let _ = err;
    CliExitCode::StorageError
}

#[verifier::external]
pub fn production_cli_exit_code_resolves() -> production_exit_code::CliExitCode {
    production_exit_code::CliExitCode::Success
}

}
