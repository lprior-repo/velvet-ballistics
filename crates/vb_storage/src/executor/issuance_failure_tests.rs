use super::issuance_test_support::*;
use crate::JournalError;
use crate::executor::ExecutorError;
use vb_core::RuntimePolicy;

#[test]
fn strict_persist_failure_is_precommit() -> TestResult {
    let fixture = PackedFixture::new()?;
    check_persist_precommit(&fixture, RuntimePolicy::Strict)?;
    check_persist_precommit(&fixture, RuntimePolicy::Journaled)?;
    check_persist_precommit(&fixture, RuntimePolicy::Relaxed)?;
    Ok(())
}

fn check_persist_precommit(fixture: &PackedFixture, policy: RuntimePolicy) -> TestResult {
    let fresh = open_test_journal()?;
    fresh.1.fail_next_persist_for_test();
    let result = fixture.submit(&fresh.1, policy);
    check_condition!(
        matches!(
            &result,
            Err(ExecutorError::Artifact(
                JournalError::StrictDurabilityFailed
            ))
        ),
        "expected StrictDurabilityFailed, got: {result:?}"
    );
    check_assert_eq!(read_counter(&fresh.1)?, None);
    check_condition!(fresh.1.compiled_ir.iter().next().is_none());
    let artifact = fixture.submit(&fresh.1, policy)?;
    check_assert_eq!(artifact.accepted_at_seq.get(), 1);
    check_assert_eq!(read_counter(&fresh.1)?, Some(1));
    fixture.check(&fresh.1, &artifact, policy)
}

#[test]
fn batch_commit_failure_is_precommit() -> TestResult {
    let fixture = PackedFixture::new()?;
    let (_dir, journal) = open_test_journal()?;

    journal.fail_next_batch_commit_for_test();
    let result = fixture.submit(&journal, RuntimePolicy::Strict);
    check_condition!(
        matches!(
            &result,
            Err(ExecutorError::Artifact(JournalError::Fjall(e)))
                if matches!(
                    e,
                    fjall::Error::Io(io) if io.kind() == std::io::ErrorKind::Other
                )
        ),
        "expected Fjall(Io(Other)) wrapped in Artifact, got: {result:?}"
    );
    check_assert_eq!(read_counter(&journal)?, None);
    check_condition!(journal.compiled_ir.iter().next().is_none());

    let artifact = fixture.submit(&journal, RuntimePolicy::Strict)?;
    check_assert_eq!(artifact.accepted_at_seq.get(), 1);
    fixture.check(&journal, &artifact, RuntimePolicy::Strict)
}

#[test]
fn compiled_ir_readback_failure_is_postcommit() -> TestResult {
    let fixture = PackedFixture::new()?;
    let (_dir, journal) = open_test_journal()?;

    let mut expected = fixture.prepare(RuntimePolicy::Strict)?;
    expected.accepted_at_seq = crate::EventSeq::new(1);
    expected.digest = crate::admission::accepted_artifact_digest(&expected)?;
    expected.verification.digest = expected.digest;

    journal.fail_next_compiled_ir_readback_for_test();
    let result = fixture.submit(&journal, RuntimePolicy::Strict);
    check_condition!(
        matches!(&result, Err(ExecutorError::Corrupt)),
        "expected Corrupt, got: {result:?}"
    );

    check_assert_eq!(read_counter(&journal)?, Some(1));
    fixture.check(&journal, &expected, RuntimePolicy::Strict)?;

    let artifact2 = fixture.submit(&journal, RuntimePolicy::Strict)?;
    check_assert_eq!(artifact2.accepted_at_seq.get(), 2);
    fixture.check(&journal, &artifact2, RuntimePolicy::Strict)
}

#[test]
fn empty_packs_yield_pack_mismatch() -> TestResult {
    let fixture = PackedFixture::new()?;
    let (_dir, journal) = open_test_journal()?;

    let result = fixture.catalog.submit_artifact(
        &journal,
        &fixture.workflow,
        RuntimePolicy::Relaxed,
        std::slice::from_ref(&fixture.contract),
        &[],
    );
    check_condition!(
        matches!(&result, Err(ExecutorError::PackMismatch)),
        "expected PackMismatch for empty packs, got: {result:?}"
    );

    check_assert_eq!(read_counter(&journal)?, None);
    check_condition!(journal.compiled_ir.iter().next().is_none());
    Ok(())
}
