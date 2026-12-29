use crate::RuntimeResult;
use crate::journal::QueuedStorageRuntimeJournal;
use crate::shard::helpers::timer::with_test_time;
use std::sync::atomic::{AtomicBool, Ordering};
use vb_storage::{EventSeq, FjallJournal, JournalEvent, JournalWriterQueue, StorageLimits};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(98_321);

struct Port {
    inner: QueuedStorageRuntimeJournal,
    before: AtomicBool,
    after: AtomicBool,
}

impl RuntimeJournal for Port {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }
    fn storage_journal(&self) -> Option<Arc<FjallJournal>> {
        self.inner.storage_journal()
    }
    fn probe(&self) -> RuntimeResult<()> {
        self.inner.probe()
    }
    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        self.inner.append(event)
    }
    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> RuntimeResult<JournalEvent> {
        self.inner.convert_to_storage_event(event, seq)
    }
    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
        inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        self.inner.append_admission_batch(events, seq, inputs)
    }
    fn pending_high_water_for_run(&self, run: RunId) -> RuntimeResult<Option<EventSeq>> {
        self.inner.pending_high_water_for_run(run)
    }
    fn flush_run_prefix(&self, run: RunId) -> RuntimeResult<()> {
        if self.before.swap(false, Ordering::SeqCst) {
            return Err(vb_storage::JournalError::StrictDurabilityFailed.into());
        }
        self.inner.flush_run_prefix(run)?;
        if self.after.swap(false, Ordering::SeqCst) {
            return Err(vb_storage::JournalError::StrictDurabilityFailed.into());
        }
        Ok(())
    }
}

fn header(
    events: &[JournalEvent],
    digest: WorkflowDigest,
    artifact: WorkflowDigest,
) -> Check<&'static str> {
    for (i, event) in events.iter().enumerate() {
        check_assert_eq!(event.run_id(), RUN);
        check_assert_eq!(event.seq().get(), u64::try_from(i)?);
    }
    match events {
        [] => Ok("-"),
        [
            JournalEvent::RunAccepted { workflow, .. },
            JournalEvent::RunAdmissionBudget {
                policy: RuntimePolicy::Journaled,
                artifact_digest,
                input_digest: vb_storage::RunInputBinding::Digest(_),
                ..
            },
            JournalEvent::CompatibilityDecisionEvent { .. },
            JournalEvent::RunBudgetOriginEvent {
                started_millis: 1000,
                ..
            },
        ] if *workflow == digest && *artifact_digest == artifact => Ok("ADCO"),
        _ => Err(format!("unexpected admission history {events:?}").into()),
    }
}

fn replay(case: &str, rows: &[&str]) -> Check {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let mut parts = wait_then_finish_workflow().ok_or("workflow")?.to_parts();
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest =
        WorkflowDigest::from_bytes(*blake3::hash(&postcard::to_allocvec(&parts)?).as_bytes());
    let workflow = vb_core::CompiledWorkflow::try_from_parts(parts)?;
    let artifact =
        vb_storage::submit_artifact_with_contracts(&db, &workflow, RuntimePolicy::Journaled, &[])?;
    let capacity = if case == "Full" { 2 } else { 8 };
    let queue = Arc::new(JournalWriterQueue::new(
        capacity,
        capacity,
        StorageLimits::DEFAULT,
    )?);
    let port = Arc::new(Port {
        inner: QueuedStorageRuntimeJournal::journaled(db.clone(), queue.clone()),
        before: AtomicBool::new(case == "BeforeFlush"),
        after: AtomicBool::new(case == "AfterFlush"),
    });
    let config = ShardConfig {
        policy: RuntimePolicy::Journaled,
        ..runtime_config()
    };
    let mut runtime = Runtime::new(NonZeroUsize::MIN, config, port)?;
    let mut acknowledged = false;
    let mut history = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let op = row.split('|').nth(2).ok_or("operation")?;
        let result = match op {
            "Admit" | "Duplicate" => with_test_time(std::time::Instant::now(), Some(1000), || {
                runtime.admit_compiled_submission(
                    RUN,
                    workflow.clone(),
                    &[],
                    CapabilitySet::empty(),
                    &[],
                )
            }),
            "Persist" | "BeforeFlush" | "AfterFlush" => {
                let result = runtime.persist_admitted_run(RUN);
                acknowledged = result.is_ok();
                if acknowledged {
                    crate::runtime::power::assert_synced(&db)?;
                }
                result
            }
            _ => return Err(op.to_owned().into()),
        };
        let outcome = match result {
            Ok(()) => "Ok",
            Err(RuntimeError::RunAlreadyExists) => "Duplicate",
            Err(RuntimeError::QueueFull) => "QueueFull",
            Err(e) if e == RuntimeError::from(vb_storage::JournalError::StrictDurabilityFailed) => {
                "Unconfirmed"
            }
            Err(e) => return Err(e.into()),
        };
        let next = db.events_for_run_full(RUN)?;
        check_condition!(next.starts_with(&history));
        history = next;
        let header = header(&history, workflow.digest(), artifact.digest)?;
        let live = runtime.shards[0].run_state_contains(RUN);
        if live {
            let state = runtime.inspect_run_state(RUN)?;
            check_assert_eq!(
                state
                    .admission
                    .as_ref()
                    .ok_or("admission")?
                    .artifact_digest(),
                artifact.digest
            );
            check_assert_eq!(state.frame.pc(), StepIdx::ZERO);
        }
        check_assert_eq!(runtime.counters_snapshot().runs_submitted, u64::from(live));
        let queued = queue.pending_profile_counts()?.journaled;
        check_assert_eq!(
            queue.pending_high_water_for_run(RUN)?,
            (queued > 0).then_some(EventSeq::new(3))
        );
        let actual = format!(
            "{case}|{}|{op}|{outcome}|{queued}|{}|{header}|{}",
            index + 1,
            u8::from(live),
            u8::from(acknowledged)
        );
        check_assert_eq!(actual.as_str(), *row);
    }
    drop(runtime);
    if acknowledged {
        crate::runtime::power::lose(dir.path(), db)?;
    } else {
        drop(db);
    }
    let reopened = FjallJournal::open(dir.path(), None)?;
    check_assert_eq!(reopened.events_for_run_full(RUN)?, history);
    Ok(())
}

#[test]
fn admission_ack_replays_tlc_outcomes() -> Check {
    let rows = include_str!("../../tests/fixtures/admission_ack.txt")
        .lines()
        .collect::<Vec<_>>();
    let mut cases = rows.chunk_by(|a, b| a.split('|').next() == b.split('|').next());
    for (case, len) in [
        ("AfterFlush", 3),
        ("BeforeFlush", 3),
        ("Full", 1),
        ("Normal", 4),
    ] {
        let group = cases.next().ok_or(case)?;
        check_assert_eq!(group.len(), len);
        replay(case, group)?;
    }
    check_condition!(cases.next().is_none());
    Ok(())
}
