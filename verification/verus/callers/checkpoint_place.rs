const CALLS: [&str; 2] = ["checkpoint_place::judge", "checkpoint_place::belongs"];

#[path = "crates/vb_runtime/src/runtime/retry_validation.rs"]
mod retry_validation {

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
}

#[path = "crates/vb_runtime/src/runtime/recovery_product/retried_run.rs"]
mod retried_run {
impl RetriedRows {
    fn durable_checkpoint(
        &self,
        run: RunId,
        event: &JournalEvent,
    ) -> RuntimeResult<RunCheckpointV1> {
        let JournalEvent::RetryCheckpoint {
            run: durable_run,
            seq,
            attempt,
            step,
            payload_digest,
            payload,
        } = event
        else {
            return Err(checkpoint_mismatch());
        };
        let checkpoint = decode_durable_checkpoint(payload, payload_digest)?;
        let (claim, record) =
            self.checkpoint_record(run, (*durable_run, *attempt, seq.get()), &checkpoint);
        require_place(retry_recovery::checkpoint_place::belongs(claim, record))?;
        if checkpoint.retry_step != *step {
            return Err(checkpoint_mismatch());
        }
        Ok(checkpoint)
    }

    fn checkpoint_record(
        &self,
        run: RunId,
        (durable_run, attempt, at): (RunId, u16, u64),
        checkpoint: &RunCheckpointV1,
    ) -> (Claim, Record) {
        let claim = Claim {
            prior: checkpoint.prior_seq,
            attempt: checkpoint.run_attempt.get(),
        };
        let failure = self
            .last_failure
            .filter(|(of, seq, _)| *of == run && *seq == checkpoint.prior_seq);
        let record = Record {
            same_run: durable_run == run,
            attempt,
            at,
            head: Some(at),
            failed: failure.map(|(_, _, attempt)| attempt),
        };
        (claim, record)
    }

}

}

