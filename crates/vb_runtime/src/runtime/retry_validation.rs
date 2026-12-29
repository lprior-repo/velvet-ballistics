impl Runtime {
    /// Returns the highest fence in the durable chain, which the checkpoint does
    /// not carry.
    fn validate_retry_checkpoint_against_durable_chain(
        &self,
        run: RunId,
        checkpoint: &crate::run_checkpoint::RunCheckpointV1,
        next_seq: vb_storage::EventSeq,
    ) -> RuntimeResult<u64> {
        let journal = self.recovery_storage_journal()?;
        let events = retry_journal_events(&journal, run)?;
        validate_retry_budget_origin(&events, run, checkpoint)?;
        let durable = latest_retry_checkpoint(&events, run)?;
        validate_durable_retry_checkpoint(&events, run, checkpoint, next_seq, durable)?;
        let recovered = self.load_recovery_artifact_and_workflow(
            journal,
            checkpoint.artifact_digest,
            self.policy,
        )?;
        if charge_is_proven(&events, &recovered.workflow, checkpoint)? {
            Ok(crate::recovery::recover_highest_fencing_token(&events))
        } else {
            Err(RuntimeError::RecoveryCannotResume {
                reason: String::from("execution_accounting_unproven"),
            })
        }
    }

    fn rejected_recovery_product_error(
        product: crate::recovery::RuntimeRecoveryProduct,
    ) -> RuntimeError {
        match product {
            crate::recovery::RuntimeRecoveryProduct::CannotResume(product) => {
                RuntimeError::RecoveryCannotResume {
                    reason: String::from(product.reason()),
                }
            }
            crate::recovery::RuntimeRecoveryProduct::SummaryOnly(_)
            | crate::recovery::RuntimeRecoveryProduct::Resumable(_) => {
                RuntimeError::UnsupportedFullRecoveryHydration
            }
        }
    }
}

fn retry_journal_events(
    journal: &vb_storage::FjallJournal,
    run: RunId,
) -> RuntimeResult<Vec<vb_storage::JournalEvent>> {
    journal
        .events_for_run_full(run)
        .map_err(|error| RuntimeError::Recovery {
            error: format!("retry journal read failed: {error}"),
        })
}

fn latest_retry_checkpoint(
    events: &[vb_storage::JournalEvent],
    run: RunId,
) -> RuntimeResult<&vb_storage::JournalEvent> {
    events
        .iter()
        .rev()
        .find(|event| {
            matches!(
                event,
                vb_storage::JournalEvent::RetryCheckpoint { run: event_run, .. }
                    if *event_run == run
            )
        })
        .ok_or_else(|| RuntimeError::Recovery {
            error: "run has no durable retry checkpoint".to_string(),
        })
}

fn validate_durable_retry_checkpoint(
    events: &[vb_storage::JournalEvent],
    run: RunId,
    checkpoint: &crate::run_checkpoint::RunCheckpointV1,
    next_seq: vb_storage::EventSeq,
    durable: &vb_storage::JournalEvent,
) -> RuntimeResult<()> {
    let row = validated_retry_row(durable, checkpoint)?;
    let (claim, record) = checkpoint_record(events, run, row, checkpoint);
    require_place(retry_recovery::checkpoint_place::judge(
        claim,
        record,
        next_seq.get(),
    ))
}

fn validated_retry_row(
    durable: &vb_storage::JournalEvent,
    checkpoint: &crate::run_checkpoint::RunCheckpointV1,
) -> RuntimeResult<(RunId, u16, u64)> {
    let vb_storage::JournalEvent::RetryCheckpoint {
        run: durable_run,
        seq: durable_seq,
        attempt: durable_attempt,
        payload_digest: durable_payload_digest,
        payload: durable_payload,
        ..
    } = durable
    else {
        return Err(RuntimeError::Recovery {
            error: "run has no durable retry checkpoint".to_string(),
        });
    };

    validate_retry_checkpoint_payload(durable_payload, durable_payload_digest, checkpoint)?;
    Ok((*durable_run, *durable_attempt, durable_seq.get()))
}

/// What the checkpoint says of itself, and what the journal says of its row:
/// the run, the attempt and the place.
fn checkpoint_record(
    events: &[vb_storage::JournalEvent],
    run: RunId,
    (durable_run, attempt, at): (RunId, u16, u64),
    checkpoint: &crate::run_checkpoint::RunCheckpointV1,
) -> (
    retry_recovery::checkpoint_place::Claim,
    retry_recovery::checkpoint_place::Record,
) {
    let claim = retry_recovery::checkpoint_place::Claim {
        prior: checkpoint.prior_seq,
        attempt: checkpoint.run_attempt.get(),
    };
    let record = retry_recovery::checkpoint_place::Record {
        same_run: durable_run == run,
        attempt,
        at,
        head: events.last().map(|event| event.seq().get()),
        failed: failed_attempt_at(events, run, checkpoint.prior_seq),
    };
    (claim, record)
}

fn require_place(place: retry_recovery::checkpoint_place::Place) -> RuntimeResult<()> {
    use retry_recovery::checkpoint_place::Place;
    let error = match place {
        Place::Stands => return Ok(()),
        Place::OtherRun => "durable retry checkpoint belongs to a different run",
        Place::OtherAttempt => {
            "retry checkpoint run attempt does not match durable RetryCheckpoint"
        }
        Place::PriorOverflow => "retry checkpoint prior_seq overflow",
        Place::OtherPrior => {
            "retry checkpoint prior_seq does not match durable RetryCheckpoint position"
        }
        Place::NextOverflow => "retry checkpoint next_seq overflow",
        Place::OtherNext => "retry next_seq does not match durable RetryCheckpoint position",
        Place::Spent => "retry checkpoint has already been consumed (journal advanced past it)",
        Place::AttemptUnderflow => "retry checkpoint run_attempt underflow",
        Place::NoFailure => "retry checkpoint does not follow the run's own durable RunFailed event",
    };
    Err(RuntimeError::Recovery {
        error: error.to_string(),
    })
}

/// The attempt that failed in this row, if the row is the failure of this run.
fn failed_attempt_at(events: &[vb_storage::JournalEvent], run: RunId, seq: u64) -> Option<u16> {
    events.iter().find_map(|event| match event {
        vb_storage::JournalEvent::RunFailedEvent {
            run: event_run,
            attempt,
            ..
        } if *event_run == run && event.seq().get() == seq => Some(*attempt),
        _ => None,
    })
}

fn decode_durable_checkpoint(
    payload: &[u8],
    expected_digest: &[u8; 32],
) -> RuntimeResult<crate::run_checkpoint::RunCheckpointV1> {
    if blake3::hash(payload).as_bytes() != expected_digest {
        return Err(RuntimeError::Recovery {
            error: "durable retry checkpoint payload digest mismatch".to_string(),
        });
    }
    crate::run_checkpoint::decode_checkpoint_payload(payload).map_err(|error| {
        RuntimeError::Recovery {
            error: format!("durable retry checkpoint decode failed: {error}"),
        }
    })
}

fn validate_retry_checkpoint_payload(
    payload: &[u8],
    expected_digest: &[u8; 32],
    checkpoint: &crate::run_checkpoint::RunCheckpointV1,
) -> RuntimeResult<()> {
    if decode_durable_checkpoint(payload, expected_digest)? != *checkpoint {
        return Err(RuntimeError::Recovery {
            error: "retry checkpoint does not match durable RetryCheckpoint evidence".to_string(),
        });
    }
    Ok(())
}

fn validate_retry_budget_origin(
    events: &[vb_storage::JournalEvent],
    run: RunId,
    checkpoint: &crate::run_checkpoint::RunCheckpointV1,
) -> RuntimeResult<()> {
    let admission = crate::recovery::hydrate_run_admission_from_events(events).ok_or(
        RuntimeError::RecoveryCannotResume {
            reason: String::from("admission_missing"),
        },
    )?;
    let origin = crate::recovery::recover_run_budget_origin(events, run, &admission)?;
    let validated =
        crate::recovery::validate_recovered_lifetime_at_wall_clock(Some(&admission), origin)?;
    if checkpoint.run_started_millis == validated {
        Ok(())
    } else {
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("budget_origin_invalid"),
        })
    }
}

/// The checkpoint carries the whole frame, so the journal only has to prove the
/// charge. The summary scope alone cannot follow a loop or a parallel block.
fn charge_is_proven(
    events: &[vb_storage::JournalEvent],
    workflow: &CompiledWorkflow,
    checkpoint: &crate::run_checkpoint::RunCheckpointV1,
) -> RuntimeResult<bool> {
    use crate::recovery::RecoveredFrameCounters as Counters;
    let matches =
        |counts: Option<Counters>| counts.is_some_and(|c| c.matches_checkpoint(&checkpoint.frame));
    Ok(matches(Counters::from_retry_timer_journal(events, workflow)?)
        || matches(Counters::from_journal(events, workflow)?))
}
