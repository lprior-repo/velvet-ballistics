//      `crates/velvet_ballistics/src/exit_code.rs:1-86` with three substitutions
//          exit_code.rs:74-79 and exit_code.rs:81-86 originally
//        - The `#[cfg(test)] mod tests` block at exit_code.rs:88-205
//   - `CliExitCode` enum (10 variants, repr(u8))
//                            <- crates/velvet_ballistics/src/exit_code.rs:8-19
//   - `From<CliExitCode> for u8` (production impl)
//                            <- crates/velvet_ballistics/src/exit_code.rs:27-42
//   - `From<CliExitCode> for ExitCode` (production impl)
//                            <- crates/velvet_ballistics/src/exit_code.rs:21-25
//   - `From<vb_core::errors::CoreError> for CliExitCode` (production)
//                            <- crates/velvet_ballistics/src/exit_code.rs:74-79
//   - `From<vb_storage::error::JournalError> for CliExitCode` (production)
//                            <- crates/velvet_ballistics/src/exit_code.rs:81-86
//                               impl at exit_code.rs:27-42
//                               at exit_code.rs:189-204
// `all_variants_are_distinct` exit_code.rs:169-186
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

// `crates/velvet_ballistics/src/exit_code.rs:1-86` breaks the Verus build.
#[verifier::external]
#[path = "production_inner/_exit_code_production.rs"]
pub mod production_exit_code;

// `crates/velvet_ballistics/src/exit_code.rs:8-19` byte-for-byte:
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CliExitCode {
    // Production variant 0: `CliExitCode::Success` at exit_code.rs:9.
    Success = 0,
    // Production variant 1: `CliExitCode::RuntimeFailed` at exit_code.rs:10.
    RuntimeFailed = 1,
    // Production variant 2: `CliExitCode::ValidationFailed` at exit_code.rs:11.
    ValidationFailed = 2,
    // Production variant 3: `CliExitCode::CompileFailed` at exit_code.rs:12.
    CompileFailed = 3,
    // Production variant 4: `CliExitCode::VerificationFailed` at exit_code.rs:13.
    VerificationFailed = 4,
    // Production variant 5: `CliExitCode::StorageError` at exit_code.rs:14.
    StorageError = 5,
    // Production variant 6: `CliExitCode::IpcError` at exit_code.rs:15.
    IpcError = 6,
    // Production variant 7: `CliExitCode::ActionPolicyError` at exit_code.rs:16.
    ActionPolicyError = 7,
    // Production variant 8: `CliExitCode::ReplayDivergence` at exit_code.rs:17.
    ReplayDivergence = 8,
    // Production variant 9: `CliExitCode::LifecycleError` at exit_code.rs:18.
    LifecycleError = 9,
}

// `crates/velvet_ballistics/src/exit_code.rs:27-42`. The body is the trivial
#[verifier::external]
pub fn cli_exit_code_to_u8(code: CliExitCode) -> u8 {
    // Mirror of production From<CliExitCode> for u8 at exit_code.rs:30-39.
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

// `crates/velvet_ballistics/src/exit_code.rs:74-79`. The production body always
#[verifier::external]
pub fn core_error_to_cli_exit_code(err: production_exit_code::CoreError) -> CliExitCode {
    let _ = err;
    CliExitCode::RuntimeFailed
}

// `crates/velvet_ballistics/src/exit_code.rs:81-86`. The production body always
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
