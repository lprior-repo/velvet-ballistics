---- CONTRACTS-AS-DATA MODEL ----
-- Specification for vb-6f02: Contracts-as-Data Pipeline
--
-- This TLA+ model verifies:
--   OBL-009: Version constraint enforcement (new >= old)
--   OBL-010: CUE validation catches schema errors
--   OBL-011: Version upgrade monotonicity
--   INV-001..INV-007: Invariant satisfaction
--   INV-008: Version violation detection
--
-- Bound state space: max 100 contract files (hardware limit)

EXTENDS Integers, Sequences, FiniteSets

CONSTANT MAX_FILES

VARIABLES state

-- ============================================================
-- Types
-- ============================================================


ContractKind <- {"cli_envelope", "ui_tokens", "accepted_artifacts",
                  "evidence_bundle", "diagnostics", "gate_output"}


SemverComponent <- 0..MAX_FILE_VERSION

Semver == [major: SemverComponent, minor: SemverComponent, patch: SemverComponent]


ContractFile == {
    kind: ContractKind,
    version: Semver,
    path: STRING,
    validated: BOOLEAN
}


DiscoveryReport == {
    total: Nat,
    valid: Nat,
    invalid: Nat,
    errors_by_kind: [ContractKind -> Nat],
    version_violations: SUBSET STRING
}


ContractState == {
    files: SUBSET ContractFile,
    last_report: DiscoveryReport,
    last_validated: STRING,  
    gate_passed: BOOLEAN
}






















































































































































































































































