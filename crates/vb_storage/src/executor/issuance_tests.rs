use super::issuance_test_support::{
    PackedFixture, TestResult, minimal_workflow, open_test_journal, read_counter,
    verify_artifact_readback,
};
use crate::admission;
use vb_core::RuntimePolicy;

#[test]
fn prepare_produces_no_sequence() -> TestResult {
    for policy in [
        &RuntimePolicy::Strict,
        &RuntimePolicy::Journaled,
        &RuntimePolicy::Relaxed,
    ] {
        let fixture = PackedFixture::new()?;
        let (_dir, journal) = open_test_journal()?;
        check_assert_eq!(read_counter(&journal)?, None);
        check_condition!(journal.list_artifacts()?.is_empty());
        let artifact = fixture.prepare(*policy)?;
        check_assert_eq!(artifact.accepted_at_seq.get(), 0);
        let restored = fixture.catalog.verify_artifact(&artifact, *policy)?;
        check_assert_eq!(&restored, &fixture.workflow);
        check_assert_eq!(read_counter(&journal)?, None);
        check_condition!(journal.list_artifacts()?.is_empty());
    }
    Ok(())
}

#[test]
fn strict_submit_sequence_one() -> TestResult {
    let fixture = PackedFixture::new()?;
    let (_dir, journal) = open_test_journal()?;
    let artifact = fixture.submit(&journal, RuntimePolicy::Strict)?;
    check_assert_eq!(artifact.accepted_at_seq.get(), 1);
    check_assert_eq!(read_counter(&journal)?, Some(1));
    fixture.check(&journal, &artifact, RuntimePolicy::Strict)
}

#[test]
fn journaled_submit_sequence_one() -> TestResult {
    let fixture = PackedFixture::new()?;
    let (_dir, journal) = open_test_journal()?;
    let artifact = fixture.submit(&journal, RuntimePolicy::Journaled)?;
    check_assert_eq!(artifact.accepted_at_seq.get(), 1);
    check_assert_eq!(read_counter(&journal)?, Some(1));
    fixture.check(&journal, &artifact, RuntimePolicy::Journaled)
}

#[test]
fn relaxed_submit_sequence_one() -> TestResult {
    let fixture = PackedFixture::new()?;
    let (_dir, journal) = open_test_journal()?;
    let artifact = fixture.submit(&journal, RuntimePolicy::Relaxed)?;
    check_assert_eq!(artifact.accepted_at_seq.get(), 1);
    check_assert_eq!(read_counter(&journal)?, Some(1));
    fixture.check(&journal, &artifact, RuntimePolicy::Relaxed)
}

#[test]
fn sequential_submissions_increment() -> TestResult {
    let fixture = PackedFixture::new()?;
    let (_dir, journal) = open_test_journal()?;
    let strict = fixture.submit(&journal, RuntimePolicy::Strict)?;
    check_assert_eq!(strict.accepted_at_seq.get(), 1);
    let journaled = fixture.submit(&journal, RuntimePolicy::Journaled)?;
    check_assert_eq!(journaled.accepted_at_seq.get(), 2);
    let relaxed = fixture.submit(&journal, RuntimePolicy::Relaxed)?;
    check_assert_eq!(relaxed.accepted_at_seq.get(), 3);
    check_assert_ne!(strict.digest, journaled.digest);
    check_assert_ne!(journaled.digest, relaxed.digest);
    check_assert_ne!(strict.digest, relaxed.digest);
    fixture.check(&journal, &strict, RuntimePolicy::Strict)?;
    fixture.check(&journal, &journaled, RuntimePolicy::Journaled)?;
    fixture.check(&journal, &relaxed, RuntimePolicy::Relaxed)?;
    check_assert_eq!(read_counter(&journal)?, Some(3));
    Ok(())
}

#[test]
fn mixed_default_and_catalog_submissions() -> TestResult {
    let fixture = PackedFixture::new()?;
    let default_workflow = minimal_workflow()?;
    let (_dir, journal) = open_test_journal()?;
    let default_artifact =
        admission::submit_artifact(&journal, &default_workflow, RuntimePolicy::Relaxed)?;
    check_assert_eq!(default_artifact.accepted_at_seq.get(), 1);
    let catalog_artifact = fixture.submit(&journal, RuntimePolicy::Relaxed)?;
    check_assert_eq!(catalog_artifact.accepted_at_seq.get(), 2);
    let default_artifact2 =
        admission::submit_artifact(&journal, &default_workflow, RuntimePolicy::Relaxed)?;
    check_assert_eq!(default_artifact2.accepted_at_seq.get(), 3);
    verify_artifact_readback(&journal, default_artifact.digest, &default_artifact)?;
    verify_artifact_readback(&journal, default_artifact2.digest, &default_artifact2)?;
    fixture.check(&journal, &catalog_artifact, RuntimePolicy::Relaxed)?;
    check_assert_eq!(
        crate::admission::verify_accepted_artifact(&default_artifact)?,
        default_workflow
    );
    check_assert_eq!(
        crate::admission::verify_accepted_artifact(&default_artifact2)?,
        default_workflow
    );
    check_assert_ne!(default_artifact.digest, catalog_artifact.digest);
    check_assert_ne!(catalog_artifact.digest, default_artifact2.digest);
    check_assert_ne!(default_artifact.digest, default_artifact2.digest);
    check_assert_eq!(read_counter(&journal)?, Some(3));
    Ok(())
}

#[test]
fn journal_reopen_preserves_sequence() -> TestResult {
    use crate::FjallJournal;
    let fixture = PackedFixture::new()?;
    let (dir, journal) = open_test_journal()?;
    let artifact = fixture.submit(&journal, RuntimePolicy::Strict)?;
    check_assert_eq!(artifact.accepted_at_seq.get(), 1);
    fixture.check(&journal, &artifact, RuntimePolicy::Strict)?;
    check_assert_eq!(read_counter(&journal)?, Some(1));
    drop(journal);
    let journal2 = FjallJournal::open(dir.path(), None)?;
    fixture.check(&journal2, &artifact, RuntimePolicy::Strict)?;
    check_assert_eq!(read_counter(&journal2)?, Some(1));
    let artifact2 = fixture.submit(&journal2, RuntimePolicy::Strict)?;
    check_assert_eq!(artifact2.accepted_at_seq.get(), 2);
    fixture.check(&journal2, &artifact2, RuntimePolicy::Strict)?;
    fixture.check(&journal2, &artifact, RuntimePolicy::Strict)?;
    check_assert_ne!(artifact2.digest, artifact.digest);
    check_assert_eq!(read_counter(&journal2)?, Some(2));
    Ok(())
}
