use super::fixtures::*;
use crate::journal::{QueuedStorageRuntimeJournal, RuntimeJournal, RuntimeJournalEvent};
use crate::runtime::{Runtime, ShutdownPhase};
use crate::{RuntimeError, RuntimeResult};
use std::num::NonZeroUsize;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use vb_core::RunId;
use vb_storage::{EventSeq, JournalEvent, JournalWriterFlushReport};

struct FailShutdownPortOnce {
    inner: QueuedStorageRuntimeJournal,
    fail: AtomicBool,
    /// Write-outs that still succeed before the one that is refused.
    write_outs: AtomicUsize,
}

impl RuntimeJournal for FailShutdownPortOnce {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }

    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        self.inner.append(event)
    }
    fn append_sequenced(&self, event: RuntimeJournalEvent, seq: EventSeq) -> RuntimeResult<()> {
        self.inner.append_sequenced(event, seq)
    }
    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.inner.append_sequenced_batch(events, seq)
    }
    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
        inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        self.inner.append_admission_batch(events, seq, inputs)
    }
    fn probe(&self) -> RuntimeResult<()> {
        self.inner.probe()
    }
    fn storage_journal(&self) -> Option<Arc<vb_storage::FjallJournal>> {
        self.inner.storage_journal()
    }
    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> RuntimeResult<JournalEvent> {
        self.inner.convert_to_storage_event(event, seq)
    }
    fn write_out_queued(&self) -> RuntimeResult<JournalWriterFlushReport> {
        if self.write_outs.fetch_sub(1, Ordering::SeqCst) == 0 {
            return Err(RuntimeError::from(
                vb_storage::JournalError::StrictDurabilityFailed,
            ));
        }
        self.inner.write_out_queued()
    }
    fn drain_for_shutdown(&self) -> RuntimeResult<JournalWriterFlushReport> {
        if self.fail.swap(false, Ordering::SeqCst) {
            return Err(RuntimeError::from(
                vb_storage::JournalError::StrictDurabilityFailed,
            ));
        }
        self.inner.drain_for_shutdown()
    }
}

#[test]
fn journal_port_failure_preserves_timer_then_retry_drains_actual_fjall_queue()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal, queue) =
        storage().map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let port = Arc::new(FailShutdownPortOnce {
        inner: QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone()),
        fail: AtomicBool::new(true),
        write_outs: AtomicUsize::new(usize::MAX),
    });
    let config = crate::shard::ShardConfig {
        policy: vb_core::policy::RuntimePolicy::Journaled,
        ..Default::default()
    };
    let mut runtime = Runtime::new(NonZeroUsize::MIN, config, port)?;
    let run = RunId::new(740);
    let workflow = waiting_workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    accept_workflow(&journal, &workflow, &[])
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    runtime.submit_direct(run, workflow)?;
    proptest::prop_assert!(runtime.tick_all()?);
    let before = runtime.pending_boundary_snapshot(64);
    let queued = queue.pending_profile_counts()?.journaled;
    proptest::prop_assert!(queued > 0);
    let failure = match runtime.shutdown_graceful() {
        Err(failure) => failure,
        Ok(_) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "expected injected journal port failure",
            ));
        }
    };
    proptest::prop_assert_eq!(failure.phase(), ShutdownPhase::JournalDrain);
    proptest::prop_assert_eq!(
        failure.cause(),
        &RuntimeError::from(vb_storage::JournalError::StrictDurabilityFailed)
    );
    proptest::prop_assert_eq!(failure.remaining(), &before);
    proptest::prop_assert_eq!(&runtime.pending_boundary_snapshot(64), &before);
    proptest::prop_assert_eq!(queue.pending_profile_counts()?.journaled, queued);
    proptest::prop_assert_eq!(
        runtime.inspect_run(run, 1),
        Err(RuntimeError::ShutdownInProgress)
    );
    let report = runtime.shutdown_graceful()?;
    proptest::prop_assert_eq!(report.remaining(), &before);
    proptest::prop_assert_eq!(report.timers_released(), 1);
    proptest::prop_assert_eq!(report.journal().drained, queued);
    proptest::prop_assert_eq!(queue.pending_profile_counts()?.journaled, 0);
    let events = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(events.len(), queued);
    proptest::prop_assert!(
        !events.iter().any(|event| matches!(
            event,
            JournalEvent::RunCancelled { .. } | JournalEvent::RunFinished { .. }
        )),
        "assertion failed: {}",
        stringify!(!events.iter().any(|event| matches!(
            event,
            JournalEvent::RunCancelled { .. } | JournalEvent::RunFinished { .. }
        )))
    );
    proptest::prop_assert_eq!(runtime.shutdown_graceful()?.journal().drained, 0);
    proptest::prop_assert_eq!(journal.events_for_run(run)?, events);
    Ok(())
}

#[test]
fn full_journal_queue_is_durably_drained_after_nonwriting_command()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal, queue) =
        storage().map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let mut runtime = runtime(&journal, &queue)?;
    let run = RunId::new(750);
    let workflow = waiting_workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    accept_workflow(&journal, &workflow, &[])
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    runtime.submit_direct(run, workflow)?;
    proptest::prop_assert!(runtime.tick_all()?);
    for seq in 0..128 {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(751),
            seq: EventSeq::new(seq),
            workflow: vb_core::WorkflowDigest::from_bytes([75; 32]),
        };
        match queue.enqueue_journaled(event) {
            Ok(()) => {}
            Err(vb_storage::JournalError::QueueFull) => break,
            Err(error) => return Err(error.into()),
        }
    }
    proptest::prop_assert_eq!(queue.pending_profile_counts()?.journaled, 128);
    runtime.inspect_run(run, 75)?;
    let report = runtime.shutdown_graceful()?;
    proptest::prop_assert_eq!(report.commands_drained(), 1);
    proptest::prop_assert_eq!(report.journal().drained, 128);
    proptest::prop_assert_eq!(report.remaining().active_run_count(), 1);
    proptest::prop_assert_eq!(report.remaining().pending_timer_count(), 1);
    proptest::prop_assert_eq!(queue.pending_profile_counts()?.journaled, 0);
    proptest::prop_assert_eq!(
        journal
            .events_for_run(run)?
            .len()
            .saturating_add(journal.events_for_run(RunId::new(751))?.len()),
        128
    );
    Ok(())
}

#[test]
fn shard_failure_reports_completed_prefix_and_keeps_other_timer_authorities()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal, queue) =
        storage().map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let config = crate::shard::ShardConfig {
        policy: vb_core::policy::RuntimePolicy::Journaled,
        ..Default::default()
    };
    let mut runtime = Runtime::new(
        NonZeroUsize::new(2)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("invalid shard count"))?,
        config,
        Arc::new(QueuedStorageRuntimeJournal::journaled(
            journal.clone(),
            queue.clone(),
        )),
    )?;
    let workflow = waiting_workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    accept_workflow(&journal, &workflow, &[])
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    runtime.submit_direct(RunId::new(760), workflow)?;
    proptest::prop_assert!(runtime.tick_all()?);
    runtime.resume_run(RunId::new(761))?;
    let failure = match runtime.shutdown_graceful() {
        Err(failure) => failure,
        Ok(_) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing run must fail shard drain",
            ));
        }
    };
    proptest::prop_assert_eq!(failure.phase(), ShutdownPhase::ShardDrain { shard: 1 });
    proptest::prop_assert_eq!(failure.completed_shards(), 1);
    proptest::prop_assert_eq!(failure.cause(), &RuntimeError::RunNotFound);
    proptest::prop_assert_eq!(failure.remaining().active_run_count(), 1);
    proptest::prop_assert_eq!(failure.remaining().pending_timer_count(), 1);
    proptest::prop_assert_eq!(failure.remaining().command_queue_depth(), 0);
    proptest::prop_assert_eq!(&runtime.pending_boundary_snapshot(64), failure.remaining());
    // The rows queued before the failing command were written out to make room for it.
    proptest::prop_assert_eq!(queue.pending_profile_counts()?.journaled, 0);
    proptest::prop_assert!(journal.events_for_run(RunId::new(760))?.len() > 1);
    Ok(())
}

#[test]
fn quota_release_failure_preserves_pending_timer_authority() -> proptest::test_runner::TestCaseResult
{
    let (_dir, journal, queue) =
        storage().map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let mut runtime = runtime(&journal, &queue)?;
    runtime.set_resource_quotas(1_000_000, 1_000_000)?;
    let run = RunId::new(770);
    let mut parts = waiting_workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?
        .to_parts();
    parts.nodes = Box::from([
        vb_core::workflow::node(
            vb_core::ids::StepIdx::ZERO,
            vb_core::workflow::CompiledNodeKind::SetConst {
                value: vb_core::ids::ConstIdx::new(0),
            },
            Some(vb_core::ids::SlotIdx::ZERO),
            Some(vb_core::ids::StepIdx::new(1)),
        ),
        vb_core::workflow::node(
            vb_core::ids::StepIdx::new(1),
            vb_core::workflow::CompiledNodeKind::WaitUntil {
                deadline_slot: vb_core::ids::SlotIdx::ZERO,
            },
            None,
            Some(vb_core::ids::StepIdx::new(2)),
        ),
        vb_core::workflow::node(
            vb_core::ids::StepIdx::new(2),
            vb_core::workflow::CompiledNodeKind::Do {
                action: vb_core::ids::ActionId::new(0),
                input: vb_core::ids::SlotIdx::ZERO,
            },
            Some(vb_core::ids::SlotIdx::ZERO),
            Some(vb_core::ids::StepIdx::new(3)),
        ),
        vb_core::workflow::node(
            vb_core::ids::StepIdx::new(3),
            vb_core::workflow::CompiledNodeKind::Finish {
                result: vb_core::ids::SlotIdx::ZERO,
            },
            None,
            None,
        ),
    ]);
    parts.digest = vb_core::ids::WorkflowDigest::from_bytes([0; 32]);
    let canonical = postcard::to_allocvec(&parts)?;
    parts.digest = vb_core::ids::WorkflowDigest::from_bytes(*blake3::hash(&canonical).as_bytes());
    let workflow = vb_core::workflow::CompiledWorkflow::try_from_parts(parts)?;
    let contract = vb_core::action::ActionContract {
        id: vb_core::ids::ActionId::new(0),
        name: vb_core::action::ActionName::new("shutdown-cost-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: vb_core::action::Idempotency::DeterministicPure,
        side_effect: vb_core::action::SideEffect::None,
        retry_safety: vb_core::action::RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };
    accept_workflow(&journal, &workflow, std::slice::from_ref(&contract))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    runtime.submit_direct_with_grants_and_contracts(
        run,
        workflow,
        vb_core::capability::CapabilitySet::empty(),
        Box::from([contract]),
    )?;
    proptest::prop_assert!(runtime.tick_all()?);
    let before = runtime.pending_boundary_snapshot(64);
    proptest::prop_assert_eq!(before.active_run_count(), 1);
    proptest::prop_assert_eq!(before.pending_timer_count(), 1);
    let charged = runtime.global_cost_usage();
    proptest::prop_assert!(charged > 0);
    runtime.quota.release(None, charged)?;
    let failure = match runtime.shutdown_graceful() {
        Err(failure) => failure,
        Ok(_) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "underflowed quota must fail shutdown",
            ));
        }
    };
    proptest::prop_assert_eq!(failure.phase(), ShutdownPhase::QuotaRelease);
    proptest::prop_assert_eq!(
        failure.cause(),
        &RuntimeError::ResourceAccountingUnderflow {
            resource: "global_quota_cost_units",
        }
    );
    proptest::prop_assert_eq!(failure.remaining(), &before);
    proptest::prop_assert_eq!(runtime.pending_boundary_snapshot(64), before);
    Ok(())
}

mod drain_model {
    use super::*;

    type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
    const ROOM: usize = 2;
    /// Rows of another run that leave exactly `ROOM` places in the journal queue.
    const FILLER: usize = 62;
    const OTHER: RunId = RunId::new(800);

    struct Drain {
        _dir: tempfile::TempDir,
        journal: Arc<vb_storage::FjallJournal>,
        port: Arc<FailShutdownPortOnce>,
        runtime: Runtime,
        cancelled: Vec<RunId>,
        baseline: usize,
    }

    impl Drain {
        /// A runtime whose journal queue holds `used` of its `ROOM` free places and
        /// whose accepted commands each write as many rows as their digit says.
        fn new(used: usize, commands: &str) -> Check<Self> {
            let dir = tempfile::tempdir()?;
            let journal = Arc::new(vb_storage::FjallJournal::open(dir.path(), None)?);
            let limits = vb_storage::StorageLimits::DEFAULT;
            let queue = Arc::new(vb_storage::JournalWriterQueue::new(
                FILLER + ROOM,
                64,
                limits,
            )?);
            let port = Arc::new(FailShutdownPortOnce {
                inner: QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone()),
                fail: AtomicBool::new(false),
                write_outs: AtomicUsize::new(usize::MAX),
            });
            let config = crate::shard::ShardConfig {
                policy: vb_core::policy::RuntimePolicy::Journaled,
                ..Default::default()
            };
            let mut drain = Self {
                _dir: dir,
                runtime: Runtime::new(NonZeroUsize::MIN, config, port.clone())?,
                journal,
                port,
                cancelled: Vec::new(),
                baseline: 0,
            };
            let queued = drain.suspend_runs(commands)?;
            queue.drain_all(&drain.journal)?;
            drain.baseline = drain.stored()?;
            for run in queued {
                match run {
                    Some(run) => drain.runtime.cancel_run_from_ipc(run)?,
                    None => drain.runtime.inspect_run(OTHER, 0)?,
                }
            }
            for seq in 0..FILLER + used {
                queue.enqueue_journaled(JournalEvent::RunAccepted {
                    run: OTHER,
                    seq: EventSeq::new(u64::try_from(seq)?),
                    workflow: vb_core::WorkflowDigest::from_bytes([75; 32]),
                })?;
            }
            Ok(drain)
        }

        /// Cancelling a waiting run writes one row, and one with an action two.
        /// An inspection writes nothing and needs no run.
        fn suspend_runs(&mut self, commands: &str) -> Check<Vec<Option<RunId>>> {
            let mut queued = Vec::new();
            for (index, rows) in commands.chars().enumerate() {
                let run = RunId::new(801 + u64::try_from(index)?);
                match rows {
                    '0' => {
                        queued.push(None);
                        continue;
                    }
                    '1' => {
                        let workflow = waiting_workflow()?;
                        accept_workflow(&self.journal, &workflow, &[])?;
                        self.runtime.submit_direct(run, workflow)?;
                    }
                    '2' => submit_action(&self.runtime, &self.journal, run)?,
                    other => return Err(other.to_string().into()),
                }
                check_condition!(self.runtime.tick_all()?);
                self.port.inner.drain_all()?;
                self.cancelled.push(run);
                queued.push(Some(run));
            }
            Ok(queued)
        }

        fn stored(&self) -> Check<usize> {
            let mut rows = self.journal.events_for_run(OTHER)?.len();
            for run in &self.cancelled {
                rows += self.journal.events_for_run(*run)?.len();
            }
            Ok(rows - self.baseline)
        }

        fn finish(mut self, before: usize, [applied, stored]: [usize; 2]) -> Check {
            let report = self.runtime.shutdown_graceful()?;
            check_assert_eq!(before + report.commands_drained(), applied);
            check_assert_eq!(report.remaining().command_queue_depth(), 0);
            check_assert_eq!(report.remaining().active_run_count(), 0);
            check_assert_eq!(self.stored()?, FILLER + stored);
            for run in &self.cancelled {
                let last = self.journal.events_for_run(*run)?.pop();
                check_condition!(
                    matches!(last, Some(JournalEvent::RunCancelled { .. })),
                    "accepted cancel of {run:?} was lost: {last:?}"
                );
            }
            Ok(())
        }

        /// The write-out before command number `applied` is refused.
        fn fail(&mut self, applied: usize, stored: usize, left: usize) -> Check {
            self.port.write_outs.store(applied, Ordering::SeqCst);
            let failure = self
                .runtime
                .shutdown_graceful()
                .err()
                .ok_or("the refused write-out must fail the shutdown")?;
            check_assert_eq!(failure.phase(), ShutdownPhase::ShardDrain { shard: 0 });
            check_assert_eq!(failure.remaining().command_queue_depth(), left);
            let filler = if applied == 0 { 0 } else { FILLER };
            check_assert_eq!(self.stored()?, filler + stored);
            check_assert_eq!(self.runtime.tick_all(), Ok(false), "the shard has stopped");
            Ok(())
        }
    }

    #[test]
    fn shutdown_drain_replays_every_tlc_ending() -> Check {
        let rows = include_str!("../../tests/fixtures/shutdown_drain.txt")
            .lines()
            .map(|line| {
                let row: [&str; 7] = line
                    .split('|')
                    .collect::<Vec<_>>()
                    .try_into()
                    .map_err(|_| line.to_owned())?;
                Ok(row)
            })
            .collect::<Result<Vec<_>, String>>()?;
        let mut failures = 0;
        for [used, commands, faults, ending, applied, stored, left] in &rows {
            let (applied, stored) = (applied.parse()?, stored.parse()?);
            let mut drain = Drain::new(used.parse()?, commands)?;
            if *ending == "Failed" {
                drain.fail(applied, stored, left.parse()?)?;
                let stopped = rows
                    .iter()
                    .find(|row| row[0] == *used && row[1] == *commands && row[3] == "Stopped")
                    .ok_or("missing stop")?;
                drain.finish(applied, [stopped[4].parse()?, stopped[5].parse()?])?;
                failures += 1;
            } else if *faults == "0" {
                drain.finish(0, [applied, stored])?;
            }
        }
        check_assert_eq!((rows.len(), failures), (111, 42));
        Ok(())
    }
}
