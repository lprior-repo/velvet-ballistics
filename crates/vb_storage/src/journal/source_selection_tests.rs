use crate::admission::{bind_artifact_digest, prepare_compiled_artifact, verify_accepted_artifact};
use crate::executor::issuance_test_support::minimal_workflow;
use crate::{AcceptedArtifact, CompiledIrRecord, EventSeq, FjallJournal, JournalError};
use vb_core::RuntimePolicy::{Journaled, Strict};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn put(db: &FjallJournal, artifact: &AcceptedArtifact) -> Check {
    db.put_compiled_ir(&CompiledIrRecord {
        digest: artifact.digest,
        ir: postcard::to_allocvec(artifact)?,
    })?;
    Ok(())
}

fn check_tie(db: &FjallJournal, strict: &AcceptedArtifact, journaled: &AcceptedArtifact) -> Check {
    let source = strict.source_digest;
    check_condition!(matches!(
        db.compiled_ir_for_source_digest(source),
        Err(JournalError::ArtifactMalformed)
    ));
    for (policy, pin) in [(Strict, strict), (Journaled, journaled)] {
        let direct = db.compiled_ir(pin.digest)?.ok_or("missing pin")?;
        check_assert_eq!(
            db.compiled_ir_accepted_under(source, policy)?,
            Some(direct.clone())
        );
        check_assert_eq!(
            db.compiled_ir_accepted_for(source, policy, &[])?,
            Some(direct)
        );
    }
    Ok(())
}

#[test]
fn vb227_equal_sequence_pins_need_a_disambiguating_policy() -> Check {
    let plan = minimal_workflow()?;
    let strict = prepare_compiled_artifact(&plan, Strict, &[])?;
    let journaled = prepare_compiled_artifact(&plan, Journaled, &[])?;
    check_condition!(strict.digest != journaled.digest);
    check_assert_eq!(strict.accepted_at_seq, journaled.accepted_at_seq);
    for (first, second) in [(&strict, &journaled), (&journaled, &strict)] {
        let dir = tempfile::tempdir()?;
        let db = FjallJournal::open(dir.path(), None)?;
        put(&db, first)?;
        check_assert_eq!(
            db.compiled_ir_for_source_digest(plan.digest())?
                .ok_or("first")?
                .digest,
            first.digest
        );
        put(&db, second)?;
        check_tie(&db, &strict, &journaled)?;
        drop(db);
        let db = FjallJournal::open(dir.path(), None)?;
        check_tie(&db, &strict, &journaled)?;
        let newest = crate::submit_artifact_with_contracts(&db, &plan, Strict, &[])?;
        check_assert_eq!(
            db.compiled_ir_for_source_digest(plan.digest())?
                .ok_or("newest")?
                .digest,
            newest.digest
        );
    }
    Ok(())
}

#[test]
fn vb227_rejected_newer_pin_does_not_mask_verified_plan() -> Check {
    let dir = tempfile::tempdir()?;
    let db = FjallJournal::open(dir.path(), None)?;
    let plan = minimal_workflow()?;
    let good = crate::submit_artifact_with_contracts(&db, &plan, Strict, &[])?;
    let mut refused = good.clone();
    refused.accepted_at_seq = EventSeq::new(2);
    refused.verification.bounded_claimed = false;
    bind_artifact_digest(&mut refused)?;
    check_condition!(verify_accepted_artifact(&refused).is_err());
    put(&db, &refused)?;
    let source = plan.digest();
    for record in [
        db.compiled_ir_for_source_digest(source)?,
        db.compiled_ir_accepted_under(source, Strict)?,
        db.compiled_ir_accepted_for(source, Strict, &[])?,
    ] {
        check_assert_eq!(record.ok_or("missing verified plan")?.digest, good.digest);
    }
    check_condition!(db.compiled_ir(refused.digest)?.is_some());
    Ok(())
}
