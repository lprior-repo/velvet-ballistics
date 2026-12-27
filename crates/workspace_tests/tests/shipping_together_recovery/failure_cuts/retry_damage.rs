#![forbid(unsafe_code)]

//! A second attempt is replayed only from the checkpoint that authorised it.
//! Any damage to that evidence refuses the run and leaves its journal alone.

use super::operator_retry::{fail_for_good, pending, retry};
use super::support::{Case, RUN, TestResult};
use vb_core::SlotValue;
use vb_runtime::RuntimeError;
use vb_runtime::run_checkpoint::RunCheckpointV1;
use vb_storage::JournalEvent;

const SOURCE: &str = "version: velvet-ballistics/v1\nname: retry_damage\nwhen: {manual: {}}\ninputs: {payload: {is: list, of: number, max: 4}}\nsteps:\n  - id: first\n    do: {action: '0', input: '$input.payload'}\n  - id: between\n    set: {output: between, value: '7'}\n  - id: group\n    do: {action: '0', input: '$input.payload'}\n  - id: done\n    finish: {result: '$step.group'}\n";

type Damage = fn(&mut Vec<JournalEvent>) -> TestResult;

fn in_checkpoint(
    events: &mut [JournalEvent],
    change: impl FnOnce(&mut RunCheckpointV1),
) -> TestResult {
    let Some(JournalEvent::RetryCheckpoint {
        payload,
        payload_digest,
        ..
    }) = events
        .iter_mut()
        .find(|event| matches!(event, JournalEvent::RetryCheckpoint { .. }))
    else {
        return Err("retry checkpoint missing".into());
    };
    let mut checkpoint: RunCheckpointV1 = postcard::from_bytes(payload)?;
    change(&mut checkpoint);
    *payload = postcard::to_allocvec(&checkpoint)?;
    *payload_digest = *blake3::hash(payload).as_bytes();
    Ok(())
}

fn last_attempt(
    events: &mut [JournalEvent],
    pick: impl Fn(&JournalEvent) -> bool,
    value: u16,
) -> TestResult {
    let event = events
        .iter_mut()
        .rev()
        .find(|event| pick(event))
        .ok_or("row missing")?;
    match event {
        JournalEvent::StepStarted { attempt, .. }
        | JournalEvent::SlotWrittenEvent { attempt, .. }
        | JournalEvent::RetryCheckpoint { attempt, .. }
        | JournalEvent::RunFailedEvent { attempt, .. } => *attempt = value,
        _ => return Err("row has no attempt".into()),
    }
    Ok(())
}

const DAMAGE: [(&str, Damage); 11] = [
    ("a charge too many", |events| {
        in_checkpoint(events, |c| c.frame.executed += 1)
    }),
    ("a changed slot", |events| {
        in_checkpoint(events, |c| {
            if let Some(slot) = c.frame.slots.iter_mut().find(|slot| slot.is_none()) {
                *slot = Some(SlotValue::I64(1));
            }
        })
    }),
    ("a changed action try", |events| {
        in_checkpoint(events, |c| {
            if let Some(tries) = c.action_attempts.iter_mut().find(|tries| **tries > 0) {
                *tries += 1;
            }
        })
    }),
    ("a changed byte count", |events| {
        in_checkpoint(events, |c| c.journal_bytes_written += 1)
    }),
    ("a changed budget origin", |events| {
        in_checkpoint(events, |c| {
            c.run_started_millis = c.run_started_millis.map(|at| at - 1);
        })
    }),
    ("another run", |events| {
        in_checkpoint(events, |c| c.run_id = vb_core::RunId::new(RUN.get() + 1))
    }),
    ("a stale digest", |events| {
        for event in events.iter_mut() {
            if let JournalEvent::RetryCheckpoint { payload_digest, .. } = event {
                payload_digest[0] ^= 1;
            }
        }
        Ok(())
    }),
    ("a skipped attempt", |events| {
        last_attempt(events, |e| matches!(e, JournalEvent::StepStarted { .. }), 3)
    }),
    ("a stale attempt", |events| {
        last_attempt(events, |e| matches!(e, JournalEvent::StepStarted { .. }), 1)
    }),
    ("a slot row of the first attempt", |events| {
        last_attempt(
            events,
            |e| matches!(e, JournalEvent::SlotWrittenEvent { .. }),
            1,
        )
    }),
    ("a checkpoint for a later attempt", |events| {
        last_attempt(
            events,
            |e| matches!(e, JournalEvent::RetryCheckpoint { .. }),
            3,
        )
    }),
];

/// The first action fails for good, is retried and completes. The run then
/// waits in its second action, with a computed step in between.
fn second_attempt(case: &Case) -> TestResult<Vec<JournalEvent>> {
    let (_, mut runtime) = case.activate()?;
    fail_for_good(case, &mut runtime)?;
    runtime.tick_all()?;
    drop(runtime);
    let (journal, mut runtime) = case.open()?;
    retry(&runtime, &case.events(&journal)?)?;
    super::operator_retry::complete_next(case, &mut runtime)?;
    let ticket = super::operator_retry::next_ticket(case, &mut runtime)?;
    if ticket.run_attempt != 2 {
        return Err("the second action is not in the second attempt".into());
    }
    case.events(&journal)
}

#[test]
fn a_second_attempt_with_damaged_evidence_is_refused_unchanged() -> TestResult {
    let mut failures = Vec::new();
    for (name, damage) in DAMAGE {
        let case = Case::with_list(SOURCE.to_owned())?;
        let sound = second_attempt(&case)?;
        let mut rows = sound.clone();
        damage(&mut rows)?;
        if rows == sound {
            return Err(format!("{name}: nothing was damaged").into());
        }
        for row in rows.iter().zip(&sound).filter(|(a, b)| a != b) {
            case.replace_event(row.0)?;
        }
        let (journal, mut runtime) = case.open()?;
        let refused = runtime.recover_and_resume(RUN);
        runtime.tick_all()?;
        let refused = matches!(
            refused,
            Err(RuntimeError::RecoveryCannotResume { .. } | RuntimeError::Recovery { .. })
        );
        if !refused || pending(&case, &runtime).is_some() || case.events(&journal)? != rows {
            failures.push(name);
        }
    }
    failures
        .is_empty()
        .then_some(())
        .ok_or_else(|| format!("not refused: {failures:?}").into())
}

#[test]
fn the_same_history_without_damage_resumes() -> TestResult {
    let case = Case::with_list(SOURCE.to_owned())?;
    second_attempt(&case)?;
    let (_, mut runtime) = case.open()?;
    runtime.recover_and_resume(RUN)?;
    runtime.tick_all()?;
    pending(&case, &runtime)
        .map(|_| ())
        .ok_or_else(|| "the pending action was not restored".into())
}
