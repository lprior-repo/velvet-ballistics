use super::*;
use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, InputSlotKind};
use vb_core::{CompiledWorkflow, SlotIdx, SlotValue, Taint, ValueStore, WorkflowDigest};
use vb_runtime::runtime::{CheckpointRejection, CheckpointReport, CheckpointStartup};
use vb_storage::{OwnedRunInputsRecordV1, RunHeaderRecord, RunSubmission, WorkflowSourceRecord};

use vb_storage::{BlobRecord, EventSeq, JournalEvent as J, RunSnapshot, TrimError, TrimPolicy};
const DATA: &[u8] = b"owned across retry";

fn owned_plan() -> Check<(CompiledWorkflow, SlotIdx, WorkflowSourceRecord)> {
    let source = include_str!("../fixtures/checkpoint/timed_question.yaml")
        .replace("steps:", "inputs: {items: {is: blob}}\nsteps:")
        .into_bytes();
    let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
    let mut parts =
        plan_from(include_str!("../fixtures/checkpoint/timed_question.hex"))?.to_parts();
    let slot = SlotIdx::new(parts.slot_count);
    parts.slot_count = parts.slot_count.checked_add(1).ok_or("no input slot")?;
    parts.input_slots = Box::new([CompiledInputSlot {
        slot,
        kind: InputSlotKind::Blob,
        constraint: CompiledInputConstraint::required(),
    }]);
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.semantic_source_identity = None;
    let canonical = postcard::to_allocvec(&parts)?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&canonical).into());
    let plan = vb_core::workflow::try_from_parts_detected(parts)?;
    Ok((plan, slot, WorkflowSourceRecord { digest, source }))
}

fn submit(db: &FjallJournal, runtime: &Runtime) -> Check<(SlotIdx, WorkflowDigest)> {
    let (plan, slot, source) = owned_plan()?;
    let mut store = ValueStore::with_max_slots(plan.resource_contract().max_slots);
    let id = store.insert_blob(DATA.to_vec())?;
    let roots = Box::new([(slot, SlotValue::Blob(id), Taint::Random)]);
    let bundle = vb_core::root_bundle::OwnedRootBundle::new(roots, store.checkpoint_v1(), &plan)?;
    let policy = RuntimePolicy::Strict;
    let artifact = vb_storage::admission::prepare_compiled_artifact(&plan, policy, &[])?;
    let digest = source.digest;
    let inputs = OwnedRunInputsRecordV1::new(RUN, artifact.digest, digest, &bundle, &plan)?;
    let header = RunHeaderRecord {
        run: RUN,
        workflow_id: vb_core::WorkflowId::new(0),
        compiled_digest: plan.digest(),
        status: 0,
        accepted_at_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis()
            .try_into()?,
    };
    db.commit_run_submission(
        &RunSubmission::owned(source, artifact, inputs, header)?,
        policy,
    )?;
    runtime.activate_owned_submission(RUN, digest)?;
    let artifact = db
        .events_for_run_full(RUN)?
        .into_iter()
        .find_map(|event| match event {
            J::RunAdmission {
                artifact_digest, ..
            }
            | J::RunAdmissionBudget {
                artifact_digest, ..
            } => Some(artifact_digest),
            _ => None,
        })
        .ok_or("missing admission")?;
    Ok((slot, artifact))
}

fn retry(db: &FjallJournal, runtime: &mut Runtime) -> Check {
    runtime.tick_all()?;
    runtime.tick_all()?;
    runtime.tick_all()?;
    let timer = runtime.capture_timer_entry(RUN)?;
    std::thread::sleep(
        timer
            .deadline
            .saturating_duration_since(std::time::Instant::now()),
    );
    runtime.tick_all()?;
    let rows = db.events_for_run_full(RUN)?;
    let Some(J::RetryCheckpoint { payload, seq, .. }) = rows.last() else {
        return Err(format!("no retry: {:?}", rows.last()).into());
    };
    let cp = vb_runtime::run_checkpoint::decode_checkpoint_payload(payload)?;
    runtime.recover_retry(
        RUN,
        cp,
        EventSeq::new(seq.get().checked_add(1).ok_or("retry sequence overflow")?),
    )?;
    runtime.tick_all()?;
    Ok(())
}

fn check_blob(runtime: &Runtime, slot: SlotIdx) -> Check {
    let state = runtime.inspect_run_state(RUN)?;
    let SlotValue::Blob(id) = *state.frame.read_slot(slot)? else {
        return Err("missing blob".into());
    };
    check_assert_eq!(state.store.blob(id)?, DATA);
    check_assert_eq!(state.frame.read_taint(slot)?, Taint::Random);
    Ok(())
}

#[test]
fn stale_finish_cannot_reclaim_owned_blob_after_retry_fallback() -> Check {
    let dir = tempfile::tempdir()?;
    let (slot, artifact, original, last) = persist_retry(dir.path())?;
    fallback_and_trim(dir.path(), slot)?;
    let (db, mut runtime) = open(dir.path())?;
    runtime.recover_stored_run(RUN)?;
    check_blob(&runtime, slot)?;
    // Only inject the stale terminal after valid recovery: full replay must
    // reject this inconsistent history, not silently install it as finished.
    db.append_strict(&J::RunFinished {
        run: RUN,
        seq: EventSeq::new(last.get() + 1),
        attempt: 1,
        result: SlotIdx::ZERO,
    })?;
    let history = db.events_for_run_full(RUN)?;
    expect_live(&db)?;
    check_assert_eq!(db.events_for_run_full(RUN)?, history);
    check_assert_eq!(owned_bytes(&db, artifact)?, original);
    check_condition!(
        matches!(runtime.recover_product(RUN), Err(RuntimeError::RecoveryCannotResume {reason}) if reason=="run_attempt_authority_mismatch")
    );
    check_blob(&runtime, slot)?;
    // A finish for the actual attempt must still consume the retained slot.
    db.append_strict(&J::RunFinished {
        run: RUN,
        seq: EventSeq::new(last.get() + 2),
        attempt: 2,
        result: SlotIdx::ZERO,
    })?;
    check_condition!(
        matches!(db.trim_events_for_run(RUN,POLICY),Err(TrimError::RetentionPolicyBlocks {run}) if run==RUN)
    );
    Ok(())
}

fn persist_retry(path: &Path) -> Check<(SlotIdx, WorkflowDigest, Vec<u8>, EventSeq)> {
    let (db, mut runtime) = open(path)?;
    let (slot, artifact) = submit(&db, &runtime)?;
    let original = owned_bytes(&db, artifact)?;
    retry(&db, &mut runtime)?;
    check_blob(&runtime, slot)?;
    let rows = db.events_for_run_full(RUN)?;
    let last = rows.last().ok_or("missing retry tail")?;
    check_assert_eq!(last.attempt(), Some(2), "{last:?}");
    db.put_checkpoint(RUN, last.seq(), b"damaged image")?;
    let digest = blake3::hash(DATA).into();
    db.put_blob(&BlobRecord {
        digest,
        bytes: DATA.to_vec(),
    })?;
    db.persist_strict()?;
    Ok((slot, artifact, original, last.seq()))
}

fn fallback_and_trim(path: &Path, slot: SlotIdx) -> Check {
    let (db, mut runtime) = open(path)?;
    let mut report = CheckpointReport::default();
    runtime.recover_stored_run_with_checkpoint(
        RUN,
        CheckpointStartup::On { max_bytes: 1 << 20 },
        &mut report,
    )?;
    check_assert_eq!(report.selected, None);
    check_condition!(matches!(
        report.rejected.as_slice(),
        [CheckpointRejection::Image(_)]
    ));
    check_blob(&runtime, slot)?;
    let workflow = db.run_header(RUN)?.ok_or("missing header")?.compiled_digest;
    db.put_snapshot(&RunSnapshot {
        run: RUN,
        seq: EventSeq::new(1),
        workflow,
        slots: vec![0],
        taint: vec![],
    })?;
    expect_live(&db)?;
    // The point store and the retained input own separate copies of these bytes.
    let digest = blake3::hash(DATA).into();
    db.trim_blob(digest)?;
    check_assert_eq!(db.blob(digest)?, None);
    Ok(())
}

fn owned_bytes(db: &FjallJournal, artifact: WorkflowDigest) -> Check<Vec<u8>> {
    let (plan, _, source) = owned_plan()?;
    let inputs = db
        .owned_run_inputs(RUN, artifact, source.digest, &plan)?
        .ok_or("missing retained inputs")?;
    Ok(postcard::to_allocvec(&inputs)?)
}

const POLICY: TrimPolicy = TrimPolicy {
    skip_noop_runs: true,
    retain_last_n_terminal: 1,
};

fn expect_live(db: &FjallJournal) -> Check {
    let result = db.trim_events_for_run(RUN, POLICY);
    check_condition!(
        matches!(result, Err(TrimError::DestructiveTrimDisabled { .. })),
        "{result:?}"
    );
    Ok(())
}
