#[cfg(test)]
mod journal_replay_model;
mod recover;
mod snapshot;
mod terminal;

#[cfg(test)]
use super::replay_events;
pub use recover::recover_full_journal;
#[cfg(test)]
use recover::verify_expected_policy_digests;
pub use snapshot::{load_snapshot, recover_snapshot_plus_tail};
pub use terminal::{extract_terminal, is_terminal_event};

#[cfg(test)]
mod tests {
    use super::{
        recover_full_journal, recover_snapshot_plus_tail, replay_events,
        verify_expected_policy_digests,
    };
    use crate::recovery::types::{ActionReplayTracker, RecoveryError, RunSnapshot};
    use crate::{EventSeq, FjallJournal, JournalEvent, RunInputBinding, RunPolicyPin};
    use vb_core::{
        AggregateResourceBudget, CapabilitySet, RunId, RuntimePolicy, StepIdx, WorkflowDigest,
    };

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn sample_digest(byte: u8) -> WorkflowDigest {
        WorkflowDigest::from_bytes([byte; 32])
    }

    fn admission_event(run: RunId, seq: EventSeq, policy_pin: RunPolicyPin) -> JournalEvent {
        JournalEvent::RunAdmission {
            run,
            seq,
            artifact_digest: sample_digest(0x11),
            input_digest: RunInputBinding::LegacyUnbound,
            policy_pin,
            granted_capabilities: CapabilitySet::empty(),
            policy: RuntimePolicy::Strict,
        }
    }

    fn budgeted_admission_event(
        run: RunId,
        seq: EventSeq,
        policy_pin: RunPolicyPin,
    ) -> JournalEvent {
        let budget = AggregateResourceBudget {
            max_steps_executable: 3,
            max_action_tickets: 2,
            max_parallel_in_flight: 1,
            max_retries_per_action: 1,
            max_gather_pages: 0,
            max_gather_items: 0,
            max_for_each_iterations: 0,
            max_together_branches: 0,
            max_repeat_attempts: 0,
            max_run_time_seconds: 60,
            max_result_bytes: 0,
            max_total_slots_written: 0,
            max_timer_entries: 0,
            max_trace_events: 0,
            max_queue_depth: 0,
            max_journal_batch_bytes: 0,
            max_ipc_payload_bytes: 0,
            max_blob_bytes: 0,
            max_input_bytes: 0,
            max_step_budget_per_tick: 0,
            max_transitions_per_tick: 0,
            max_open_gates: 0,
            max_signal_subscriptions: 0,
            max_incident_emissions: 0,
            max_transitions: 0,
            max_journal_bytes_total: 0,
            max_value_store_entries: 0,
            max_cost_units: 42,
        };
        JournalEvent::RunAdmissionBudget {
            run,
            seq,
            artifact_digest: sample_digest(0x12),
            input_digest: RunInputBinding::LegacyUnbound,
            policy_pin,
            granted_capabilities: CapabilitySet::empty(),
            policy: RuntimePolicy::Strict,
            budget,
        }
    }

    #[test]
    fn recover_full_journal_rejects_mismatched_and_unverified_policy_digests() -> TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(410);
        let pinned = sample_digest(0xA1);
        let wrong = sample_digest(0xB2);

        journal.append_journaled(&JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: sample_digest(0x01),
        })?;
        journal.append_journaled(&admission_event(
            run,
            EventSeq::new(1),
            RunPolicyPin::Pinned(pinned),
        ))?;

        let mut tracker = ActionReplayTracker::new();
        let mismatch = recover_full_journal(
            &journal,
            run,
            &mut tracker,
            &[],
            &[(StepIdx::new(0), pinned), (StepIdx::new(3), wrong)],
        );
        if !matches!(
            mismatch,
            Err(RecoveryError::PolicyDigestMismatch { step }) if step == StepIdx::new(3)
        ) {
            return Err(
                format!("expected PolicyDigestMismatch at step 3, got {mismatch:?}").into(),
            );
        }

        let mut tracker_ok = ActionReplayTracker::new();
        let matched = recover_full_journal(
            &journal,
            run,
            &mut tracker_ok,
            &[],
            &[(StepIdx::new(0), pinned)],
        )?;
        if matched.len() != 2 {
            return Err(format!("expected 2 replayed events, got {}", matched.len()).into());
        }

        Ok(())
    }

    #[test]
    fn verify_expected_policy_digests_covers_unverified_zero_and_budgeted() -> TestResult {
        let run = RunId::new(411);
        let pinned = sample_digest(0xC3);
        let zero = WorkflowDigest::from_bytes([0; 32]);

        let unverified = [admission_event(
            run,
            EventSeq::new(0),
            RunPolicyPin::Unverified,
        )];
        let res_unverified =
            verify_expected_policy_digests(&unverified, &[(StepIdx::new(2), pinned)]);
        if !matches!(
            res_unverified,
            Err(RecoveryError::PolicyDigestMismatch { step }) if step == StepIdx::new(2)
        ) {
            return Err(format!(
                "expected PolicyDigestMismatch for unverified, got {res_unverified:?}"
            )
            .into());
        }

        let zero_pinned = [admission_event(
            run,
            EventSeq::new(0),
            RunPolicyPin::Pinned(zero),
        )];
        let res_zero = verify_expected_policy_digests(&zero_pinned, &[(StepIdx::new(1), zero)]);
        if !matches!(
            res_zero,
            Err(RecoveryError::PolicyDigestMismatch { step }) if step == StepIdx::new(1)
        ) {
            return Err(
                format!("expected PolicyDigestMismatch for zero digest, got {res_zero:?}").into(),
            );
        }

        let budgeted = [budgeted_admission_event(
            run,
            EventSeq::new(0),
            RunPolicyPin::Pinned(pinned),
        )];
        verify_expected_policy_digests(&budgeted, &[(StepIdx::new(0), pinned)])?;

        Ok(())
    }

    #[test]
    fn replay_events_rejects_max_seq_sentinel_duplicates_and_mixed_runs() -> TestResult {
        let run_a = RunId::new(412);
        let run_b = RunId::new(413);
        let max_event = JournalEvent::StepStarted {
            run: run_a,
            seq: EventSeq::MAX,
            step: StepIdx::ZERO,
            attempt: 1,
        };

        let mut tracker = ActionReplayTracker::new();
        let dup_max = replay_events(&[max_event.clone(), max_event.clone()], &mut tracker, &[]);
        if !matches!(dup_max, Err(RecoveryError::ReplayDivergence { .. })) {
            return Err(
                format!("expected ReplayDivergence for duplicate MAX, got {dup_max:?}").into(),
            );
        }

        let single_max = replay_events(&[max_event], &mut tracker, &[]);
        if !matches!(single_max, Err(RecoveryError::ReplayDivergence { .. })) {
            return Err(
                format!("expected ReplayDivergence for single MAX, got {single_max:?}").into(),
            );
        }

        let mixed = replay_events(
            &[
                JournalEvent::StepStarted {
                    run: run_a,
                    seq: EventSeq::ZERO,
                    step: StepIdx::ZERO,
                    attempt: 1,
                },
                JournalEvent::StepStarted {
                    run: run_b,
                    seq: EventSeq::new(1),
                    step: StepIdx::ZERO,
                    attempt: 1,
                },
            ],
            &mut tracker,
            &[],
        );
        if !matches!(mixed, Err(RecoveryError::ReplayDivergence { .. })) {
            return Err(format!("expected ReplayDivergence for mixed runs, got {mixed:?}").into());
        }

        Ok(())
    }

    #[test]
    fn recover_snapshot_plus_tail_rejects_gap_and_wrong_run() -> TestResult {
        let run = RunId::new(414);
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(5),
            workflow: sample_digest(0x22),
            slots: Vec::new(),
            taint: Vec::new(),
        };
        let mut tracker = ActionReplayTracker::new();

        let gap = recover_snapshot_plus_tail(
            &snapshot,
            &[JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(7),
                step: StepIdx::ZERO,
                attempt: 1,
            }],
            &mut tracker,
            &[],
        );
        if !matches!(gap, Err(RecoveryError::ReplayDivergence { .. })) {
            return Err(
                format!("expected ReplayDivergence for snapshot-tail gap, got {gap:?}").into(),
            );
        }

        let wrong_run = recover_snapshot_plus_tail(
            &snapshot,
            &[JournalEvent::StepStarted {
                run: RunId::new(415),
                seq: EventSeq::new(6),
                step: StepIdx::ZERO,
                attempt: 1,
            }],
            &mut tracker,
            &[],
        );
        if !matches!(wrong_run, Err(RecoveryError::ReplayDivergence { .. })) {
            return Err(
                format!("expected ReplayDivergence for wrong run, got {wrong_run:?}").into(),
            );
        }

        Ok(())
    }
}
