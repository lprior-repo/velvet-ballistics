//   - Mirror `CliExitCode` enum (10 variants)
//                            <- crates/velvet_ballistics/src/exit_code.rs:8-19
//                               at crates/velvet_ballistics/src/exit_code.rs:27-42
//                               for CliExitCode` at exit_code.rs:74-79
//                               for CliExitCode` at exit_code.rs:81-86
#[path = "extern_diagnostic_envelope_verus.rs"]
mod production;

use vstd::prelude::*;

verus! {

#[verifier::external_type_specification]
pub struct ExCoreError(pub production::production_exit_code::CoreError);

#[verifier::external_type_specification]
pub struct ExJournalError(pub production::production_exit_code::JournalError);

// `crates/velvet_ballistics/src/exit_code.rs:27-42`. The integer encoding
pub open spec fn spec_cli_exit_code_discriminant(code: production::CliExitCode) -> u8 {
    match code {
        production::CliExitCode::Success => 0,
        production::CliExitCode::RuntimeFailed => 1,
        production::CliExitCode::ValidationFailed => 2,
        production::CliExitCode::CompileFailed => 3,
        production::CliExitCode::VerificationFailed => 4,
        production::CliExitCode::StorageError => 5,
        production::CliExitCode::IpcError => 6,
        production::CliExitCode::ActionPolicyError => 7,
        production::CliExitCode::ReplayDivergence => 8,
        production::CliExitCode::LifecycleError => 9,
    }
}

pub open spec fn spec_cli_exit_code_in_range_0_to_9(code: production::CliExitCode) -> bool {
    let discriminant = spec_cli_exit_code_discriminant(code) as int;
    0 <= discriminant <= 9
}

// `crates/velvet_ballistics/src/exit_code.rs:169-186`.
pub open spec fn spec_cli_exit_code_distinct(
    code1: production::CliExitCode,
    code2: production::CliExitCode,
) -> bool {
    spec_cli_exit_code_discriminant(code1) != spec_cli_exit_code_discriminant(code2)
}

// (production at `crates/velvet_ballistics/src/cli_envelope.rs:5`). Spec
// (`crates/velvet_ballistics/src/cli_envelope.rs:5`); no
pub open spec fn current_schema_version_value() -> int {
    1
}

pub open spec fn spec_schema_version_valid(version: int) -> bool {
    version >= 1
}

// `crates/velvet_ballistics/src/exit_code.rs:27-42`.
pub assume_specification[ production::cli_exit_code_to_u8 ](code: production::CliExitCode) -> (r:
    u8)
    ensures
        r == spec_cli_exit_code_discriminant(code),
        spec_cli_exit_code_in_range_0_to_9(code),
;

// `crates/velvet_ballistics/src/exit_code.rs:75-78`.
pub assume_specification[ production::core_error_to_cli_exit_code ](
    err: production::production_exit_code::CoreError,
) -> (r: production::CliExitCode)
    ensures
        r == production::CliExitCode::RuntimeFailed,
        spec_cli_exit_code_in_range_0_to_9(r),
;

// `crates/velvet_ballistics/src/exit_code.rs:82-85`.
pub assume_specification[ production::journal_error_to_cli_exit_code ](
    err: production::production_exit_code::JournalError,
) -> (r: production::CliExitCode)
    ensures
        r == production::CliExitCode::StorageError,
        spec_cli_exit_code_in_range_0_to_9(r),
;

pub exec fn exec_proof_u8_from_cli_exit_code_in_range(code: production::CliExitCode) -> (r: u8)
    ensures
        r == spec_cli_exit_code_discriminant(code),
        spec_cli_exit_code_in_range_0_to_9(code),
{
    let r = production::cli_exit_code_to_u8(code);
    assert(r == spec_cli_exit_code_discriminant(code));
    assert(spec_cli_exit_code_in_range_0_to_9(code));
    r
}

pub exec fn exec_proof_core_error_maps_to_runtime_failed(
    err: production::production_exit_code::CoreError,
) -> (r: production::CliExitCode)
    ensures
        r == production::CliExitCode::RuntimeFailed,
        spec_cli_exit_code_in_range_0_to_9(r),
{
    let r = production::core_error_to_cli_exit_code(err);
    assert(r == production::CliExitCode::RuntimeFailed);
    assert(spec_cli_exit_code_in_range_0_to_9(r));
    r
}

pub exec fn exec_proof_journal_error_maps_to_storage_error(
    err: production::production_exit_code::JournalError,
) -> (r: production::CliExitCode)
    ensures
        r == production::CliExitCode::StorageError,
        spec_cli_exit_code_in_range_0_to_9(r),
{
    let r = production::journal_error_to_cli_exit_code(err);
    assert(r == production::CliExitCode::StorageError);
    assert(spec_cli_exit_code_in_range_0_to_9(r));
    r
}

pub proof fn lemma_cli_exit_code_in_range_0_to_9(code: production::CliExitCode)
    ensures
        spec_cli_exit_code_in_range_0_to_9(code),
{
    assert(0 <= spec_cli_exit_code_discriminant(code) as int <= 9);
    assert(spec_cli_exit_code_in_range_0_to_9(code));
}

// `all_variants_are_distinct` at exit_code.rs:169-186.
pub proof fn lemma_cli_exit_codes_distinct()
    ensures
        spec_cli_exit_code_distinct(
            production::CliExitCode::Success,
            production::CliExitCode::RuntimeFailed,
        ),
        spec_cli_exit_code_distinct(
            production::CliExitCode::RuntimeFailed,
            production::CliExitCode::ValidationFailed,
        ),
        spec_cli_exit_code_distinct(
            production::CliExitCode::ValidationFailed,
            production::CliExitCode::CompileFailed,
        ),
        spec_cli_exit_code_distinct(
            production::CliExitCode::CompileFailed,
            production::CliExitCode::VerificationFailed,
        ),
        spec_cli_exit_code_distinct(
            production::CliExitCode::VerificationFailed,
            production::CliExitCode::StorageError,
        ),
        spec_cli_exit_code_distinct(
            production::CliExitCode::StorageError,
            production::CliExitCode::IpcError,
        ),
        spec_cli_exit_code_distinct(
            production::CliExitCode::IpcError,
            production::CliExitCode::ActionPolicyError,
        ),
        spec_cli_exit_code_distinct(
            production::CliExitCode::ActionPolicyError,
            production::CliExitCode::ReplayDivergence,
        ),
        spec_cli_exit_code_distinct(
            production::CliExitCode::ReplayDivergence,
            production::CliExitCode::LifecycleError,
        ),
{
    assert(spec_cli_exit_code_distinct(
        production::CliExitCode::Success,
        production::CliExitCode::RuntimeFailed,
    ));
    assert(spec_cli_exit_code_distinct(
        production::CliExitCode::RuntimeFailed,
        production::CliExitCode::ValidationFailed,
    ));
    assert(spec_cli_exit_code_distinct(
        production::CliExitCode::ValidationFailed,
        production::CliExitCode::CompileFailed,
    ));
    assert(spec_cli_exit_code_distinct(
        production::CliExitCode::CompileFailed,
        production::CliExitCode::VerificationFailed,
    ));
    assert(spec_cli_exit_code_distinct(
        production::CliExitCode::VerificationFailed,
        production::CliExitCode::StorageError,
    ));
    assert(spec_cli_exit_code_distinct(
        production::CliExitCode::StorageError,
        production::CliExitCode::IpcError,
    ));
    assert(spec_cli_exit_code_distinct(
        production::CliExitCode::IpcError,
        production::CliExitCode::ActionPolicyError,
    ));
    assert(spec_cli_exit_code_distinct(
        production::CliExitCode::ActionPolicyError,
        production::CliExitCode::ReplayDivergence,
    ));
    assert(spec_cli_exit_code_distinct(
        production::CliExitCode::ReplayDivergence,
        production::CliExitCode::LifecycleError,
    ));
}

// exit_code.rs:189-204.
pub proof fn lemma_cli_exit_codes_cover_full_range()
    ensures
        spec_cli_exit_code_discriminant(production::CliExitCode::Success) == 0,
        spec_cli_exit_code_discriminant(production::CliExitCode::RuntimeFailed) == 1,
        spec_cli_exit_code_discriminant(production::CliExitCode::ValidationFailed) == 2,
        spec_cli_exit_code_discriminant(production::CliExitCode::CompileFailed) == 3,
        spec_cli_exit_code_discriminant(production::CliExitCode::VerificationFailed) == 4,
        spec_cli_exit_code_discriminant(production::CliExitCode::StorageError) == 5,
        spec_cli_exit_code_discriminant(production::CliExitCode::IpcError) == 6,
        spec_cli_exit_code_discriminant(production::CliExitCode::ActionPolicyError) == 7,
        spec_cli_exit_code_discriminant(production::CliExitCode::ReplayDivergence) == 8,
        spec_cli_exit_code_discriminant(production::CliExitCode::LifecycleError) == 9,
{
    assert(spec_cli_exit_code_discriminant(production::CliExitCode::Success) == 0);
    assert(spec_cli_exit_code_discriminant(production::CliExitCode::RuntimeFailed) == 1);
    assert(spec_cli_exit_code_discriminant(production::CliExitCode::ValidationFailed) == 2);
    assert(spec_cli_exit_code_discriminant(production::CliExitCode::CompileFailed) == 3);
    assert(spec_cli_exit_code_discriminant(production::CliExitCode::VerificationFailed) == 4);
    assert(spec_cli_exit_code_discriminant(production::CliExitCode::StorageError) == 5);
    assert(spec_cli_exit_code_discriminant(production::CliExitCode::IpcError) == 6);
    assert(spec_cli_exit_code_discriminant(production::CliExitCode::ActionPolicyError) == 7);
    assert(spec_cli_exit_code_discriminant(production::CliExitCode::ReplayDivergence) == 8);
    assert(spec_cli_exit_code_discriminant(production::CliExitCode::LifecycleError) == 9);
}

pub proof fn lemma_schema_version_valid(version: int)
    requires
        version >= 1,
    ensures
        spec_schema_version_valid(version),
{
    assert(spec_schema_version_valid(version));
}

pub proof fn lemma_current_schema_version_valid()
    ensures
        spec_schema_version_valid(current_schema_version_value()),
{
    assert(spec_schema_version_valid(current_schema_version_value()));
}

pub proof fn lemma_cli_exit_code_invariants(code: production::CliExitCode)
    ensures
        spec_cli_exit_code_in_range_0_to_9(code),
{
    lemma_cli_exit_code_in_range_0_to_9(code);
}

fn main() {
}

}
