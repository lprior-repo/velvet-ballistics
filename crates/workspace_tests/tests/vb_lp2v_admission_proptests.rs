#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::ensure;

use proptest::prelude::*;
use rand::SeedableRng;
use rand::rngs::StdRng;
use vb_core::value::ConstValue;
use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts, node};
use vb_core::{CompiledWorkflow, ConstIdx, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::FjallJournal;
use vb_storage::admission::VerificationWarning;
use vb_storage::admission::submit_artifact;

fn minimal_workflow(value: i64) -> Result<CompiledWorkflow, String> {
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("pi_test"),
        digest: WorkflowDigest::from_bytes([0u8; 32]),
        nodes: Box::new([
            node(
                StepIdx::new(0),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
        ]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([ConstValue::I64(value)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    };

    let hash_bytes =
        postcard::to_allocvec(&parts).map_err(|e| format!("serialize parts for digest: {e}"))?;
    let computed = blake3::hash(&hash_bytes);
    parts.digest = WorkflowDigest::from_bytes(computed.into());

    CompiledWorkflow::try_from_parts(parts).map_err(|e| e.to_string())
}

struct TestJournal {
    journal: FjallJournal,
    _dir: tempfile::TempDir,
}

impl std::ops::Deref for TestJournal {
    type Target = FjallJournal;
    fn deref(&self) -> &Self::Target {
        &self.journal
    }
}

fn temp_journal() -> Result<TestJournal, vb_storage::JournalError> {
    let dir = tempfile::tempdir().map_err(|_| vb_storage::JournalError::ArtifactMalformed)?;
    let journal = FjallJournal::open(dir.path(), None)?;
    Ok(TestJournal { journal, _dir: dir })
}

proptest! {
    #[test]
    fn pi_01_verification_warning_gate_range_exhaustive(gate in 0u8..=255u8) {
        let warning = VerificationWarning {
            code: 1,
            message: Box::from("pi01 invariant test"),
            gate,
        };
        let is_valid = warning.is_valid();
        let in_range =
            (VerificationWarning::MIN_GATE..=VerificationWarning::MAX_GATE).contains(&gate);
        prop_assert_eq!(
            is_valid,
            in_range,
            "is_valid() = {} for gate={}, expected {} (gate in [1,15] = {})",
            is_valid,
            gate,
            in_range,
            in_range
        );
    }
}

#[test]
fn pi_01_gate_boundary_min_is_valid() {
    let warning = VerificationWarning {
        code: 1,
        message: Box::from("min gate boundary"),
        gate: VerificationWarning::MIN_GATE,
    };
    assert!(
        warning.is_valid(),
        "gate {} (MIN_GATE) must be valid",
        VerificationWarning::MIN_GATE
    );
}

#[test]
fn pi_01_gate_boundary_max_is_valid() {
    let warning = VerificationWarning {
        code: 1,
        message: Box::from("max gate boundary"),
        gate: VerificationWarning::MAX_GATE,
    };
    assert!(
        warning.is_valid(),
        "gate {} (MAX_GATE) must be valid",
        VerificationWarning::MAX_GATE
    );
}

#[test]
fn pi_01_gate_zero_is_invalid() {
    let warning = VerificationWarning {
        code: 1,
        message: Box::from("gate zero boundary"),
        gate: 0,
    };
    assert!(!warning.is_valid(), "gate 0 must be invalid");
}

#[test]
fn pi_01_gate_one_past_max_is_invalid() -> Result<(), Box<dyn std::error::Error>> {
    let past_max = VerificationWarning::MAX_GATE
        .checked_add(1)
        .ok_or("MAX_GATE overflow")?;
    let warning = VerificationWarning {
        code: 1,
        message: Box::from("one past max gate boundary"),
        gate: past_max,
    };
    ensure!(
        !warning.is_valid(),
        "gate {} (MAX_GATE+1) must be invalid",
        past_max
    )?;
    Ok(())
}

proptest! {
    #[test]
    fn pi_02_digest_roundtrip_relaxed(seed in 0u64..1000u64) {
        let _rng = StdRng::seed_from_u64(seed);
        let value_base = 42i64;
        let rem = seed
            .checked_rem(10)
            .ok_or_else(|| TestCaseError::fail("remainder failed"))?;
        let offset = i64::try_from(rem)
            .map_err(|e| TestCaseError::fail(format!("seed offset conversion failed: {e}")))?;
        let value = value_base
            .checked_add(offset)
            .ok_or_else(|| TestCaseError::fail("value overflow"))?;
        std::hint::black_box(value);
        let journal = match temp_journal() {
            Ok(j) => j,
            Err(e) => { prop_assume!(false, "journal open failed: {}", e); return Ok(()); }
        };
        let workflow = match minimal_workflow(value) {
            Ok(w) => w,
            Err(e) => { prop_assume!(false, "workflow build failed: {}", e); return Ok(()); }
        };
        let expected_source_digest = workflow.digest();

        let artifact = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Relaxed)
            .map_err(|e| TestCaseError::fail(format!("submit_artifact(relaxed) should succeed: {e:?}")))?;
        let artifact_digest = artifact.digest;
        prop_assert_eq!(
            artifact.source_digest,
            expected_source_digest,
            "artifact.source_digest must match workflow.digest()"
        );
        prop_assert_eq!(
            artifact.verification.digest,
            artifact_digest,
            "verification digest must match artifact.digest"
        );

        let loaded = journal
            .compiled_ir(artifact_digest)
            .map_err(|e| TestCaseError::fail(format!("compiled_ir read failed: {e}")))?;
        let record = loaded
            .ok_or_else(|| TestCaseError::fail("artifact must be readable after submit_artifact"))?;
        prop_assert_eq!(record.digest, artifact_digest);
    }
}

proptest! {
    #[test]
    fn pi_02_digest_roundtrip_journaled(seed in 0u64..1000u64) {
        let _rng = StdRng::seed_from_u64(seed);
        let value_base = 42i64;
        let rem = seed
            .checked_rem(10)
            .ok_or_else(|| TestCaseError::fail("remainder failed"))?;
        let offset = i64::try_from(rem)
            .map_err(|e| TestCaseError::fail(format!("seed offset conversion failed: {e}")))?;
        let value = value_base
            .checked_add(offset)
            .ok_or_else(|| TestCaseError::fail("value overflow"))?;
        std::hint::black_box(value);
        let journal = match temp_journal() {
            Ok(j) => j,
            Err(e) => { prop_assume!(false, "journal open failed: {}", e); return Ok(()); }
        };
        let workflow = match minimal_workflow(value) {
            Ok(w) => w,
            Err(e) => { prop_assume!(false, "workflow build failed: {}", e); return Ok(()); }
        };
        let expected_source_digest = workflow.digest();

        let artifact = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Journaled)
            .map_err(|e| TestCaseError::fail(format!("submit_artifact(journaled) should succeed: {e:?}")))?;
        let artifact_digest = artifact.digest;
        prop_assert_eq!(artifact.source_digest, expected_source_digest);
        prop_assert_eq!(artifact.verification.digest, artifact_digest);

        let loaded = journal
            .compiled_ir(artifact_digest)
            .map_err(|e| TestCaseError::fail(format!("compiled_ir read failed: {e}")))?;
        let record = loaded
            .ok_or_else(|| TestCaseError::fail("artifact must be readable from journal"))?;
        prop_assert_eq!(record.digest, artifact_digest);
    }
}

proptest! {
    #[test]
    fn pi_02_digest_roundtrip_strict(seed in 0u64..1000u64) {
        let _rng = StdRng::seed_from_u64(seed);
        let value_base = 42i64;
        let rem = seed
            .checked_rem(10)
            .ok_or_else(|| TestCaseError::fail("remainder failed"))?;
        let offset = i64::try_from(rem)
            .map_err(|e| TestCaseError::fail(format!("seed offset conversion failed: {e}")))?;
        let value = value_base
            .checked_add(offset)
            .ok_or_else(|| TestCaseError::fail("value overflow"))?;
        std::hint::black_box(value);
        let journal = match temp_journal() {
            Ok(j) => j,
            Err(e) => { prop_assume!(false, "journal open failed: {}", e); return Ok(()); }
        };
        let workflow = match minimal_workflow(value) {
            Ok(w) => w,
            Err(e) => { prop_assume!(false, "workflow build failed: {}", e); return Ok(()); }
        };
        let expected_source_digest = workflow.digest();

        let artifact = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Strict)
            .map_err(|e| TestCaseError::fail(format!("submit_artifact(strict) should succeed: {e:?}")))?;
        let artifact_digest = artifact.digest;
        prop_assert_eq!(artifact.source_digest, expected_source_digest);
        prop_assert_eq!(artifact.verification.digest, artifact_digest);

        let loaded = journal
            .compiled_ir(artifact_digest)
            .map_err(|e| TestCaseError::fail(format!("compiled_ir read failed: {e}")))?;
        let record = loaded
            .ok_or_else(|| TestCaseError::fail("artifact must be readable from journal"))?;
        prop_assert_eq!(record.digest, artifact_digest);
    }
}

#[test]
fn pi_02_antiinvariant_tampered_digest_rejected() -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::RuntimePolicy;

    let journal = temp_journal()?;

    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::from("tampered"),
        digest: WorkflowDigest::from_bytes([0xFFu8; 32]),
        nodes: Box::new([
            node(
                StepIdx::new(0),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
        ]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([ConstValue::I64(42)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    };
    let tampered = CompiledWorkflow::try_from_parts(parts)?;

    let result_journaled = submit_artifact(&journal, &tampered, RuntimePolicy::Journaled);
    ensure!(
        matches!(
            result_journaled,
            Err(vb_storage::JournalError::ArtifactChecksumMismatch)
        ),
        "Journaled must reject tampered digest, got {:?}",
        result_journaled
    )?;

    let result_strict = submit_artifact(&journal, &tampered, RuntimePolicy::Strict);
    ensure!(
        matches!(
            result_strict,
            Err(vb_storage::JournalError::ArtifactChecksumMismatch)
        ),
        "Strict must reject tampered digest, got {:?}",
        result_strict
    )?;

    let result_relaxed = submit_artifact(&journal, &tampered, RuntimePolicy::Relaxed);
    ensure!(
        matches!(
            result_relaxed,
            Err(vb_storage::JournalError::ArtifactChecksumMismatch)
        ),
        "Relaxed must reject tampered digest, got {:?}",
        result_relaxed
    )?;
    Ok(())
}
