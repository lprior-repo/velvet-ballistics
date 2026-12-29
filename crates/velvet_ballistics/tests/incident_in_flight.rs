#![forbid(unsafe_code)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

use std::process::Command;
use vb_core::action::compute_action_idempotency_key;
use vb_core::ids::SeqNo;
use vb_core::{ActionId, ActionTicket, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::journal::incident::{SideEffectCertainty as Certainty, analyze_incident_events};
use vb_storage::{EventSeq, FjallJournal, JournalEvent as E};

type Check = Result<(), Box<dyn std::error::Error>>;

fn ticket() -> ActionTicket {
    let run = RunId::new(19);
    let seq = SeqNo::new(2);
    let action = ActionId::new(7);
    ActionTicket {
        run,
        step: StepIdx::new(3),
        action,
        seq,
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_action_idempotency_key(run, 1, seq, action),
        capacity: 2,
        fencing_token: 987654321,
    }
}

fn scheduled(t: ActionTicket) -> E {
    E::ActionScheduledTicket {
        run: t.run,
        seq: EventSeq::new(2),
        ticket: t,
        input: SlotIdx::new(0),
        output: SlotIdx::new(1),
        action_abi_digest: WorkflowDigest::from_bytes([42; 32]),
    }
}

fn failed(seq: u64) -> E {
    E::RunFailedEvent {
        run: ticket().run,
        seq: EventSeq::new(seq),
        attempt: 1,
    }
}

#[test]
fn expired_ticket_is_unknown_in_persisted_incident() -> Check {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let t = ticket();
    for row in [
        E::RunAccepted {
            run: t.run,
            seq: EventSeq::ZERO,
            workflow: WorkflowDigest::from_bytes([1; 32]),
        },
        E::StepStarted {
            run: t.run,
            seq: EventSeq::new(1),
            step: t.step,
            attempt: 1,
        },
        scheduled(t),
        failed(3),
    ] {
        journal.append_strict(&row)?;
    }
    drop(journal);
    let out = Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args(["incident", "19", "--emit", "yaml", "--db"])
        .arg(dir.path())
        .output()?;
    check_condition!(out.status.success());
    check_condition!(out.stderr.is_empty());
    let report: serde_json::Value = serde_saphyr::from_str(&String::from_utf8(out.stdout)?)?;
    check_assert_eq!(
        report.get("side_effects").ok_or("side_effects")?,
        &serde_json::json!([{"action":7,"step":3,"certainty":"unknown"}])
    );
    check_assert_eq!(
        report.get("failure_code").ok_or("failure_code")?,
        "RunFailed"
    );
    check_assert_eq!(
        report.get("repair_hints").ok_or("repair_hints")?,
        &serde_json::json!([
            "check the external system for abandoned actions before retry or compensation",
            "investigate step output and engine logs for the failed step"
        ])
    );
    check_assert_eq!(report.as_object().map(|m| m.len()), Some(5));
    check_assert_eq!(report.get("run_id").ok_or("run_id")?, "19");
    check_assert_eq!(report.get("failed_at_step").ok_or("failed_at_step")?, &3);
    Ok(())
}

#[test]
fn live_ticket_waits_for_terminal_and_abandonment_counts_once() -> Check {
    let t = ticket();
    check_condition!(
        analyze_incident_events(&[scheduled(t)])
            .side_effects
            .is_empty()
    );
    let abandoned = E::ActionAbandoned {
        run: t.run,
        seq: EventSeq::new(3),
        ticket: t,
    };
    let killed = E::RunKilled {
        run: t.run,
        seq: EventSeq::new(4),
        attempt: 1,
    };
    for rows in [
        vec![scheduled(t), abandoned, killed.clone()],
        vec![scheduled(t), killed],
    ] {
        let a = analyze_incident_events(&rows);
        check_assert_eq!(a.side_effects.len(), 1);
        check_condition!(matches!(
            a.side_effects.first().map(|e| &e.certainty),
            Some(Certainty::Unknown)
        ));
    }
    Ok(())
}

fn completion(t: ActionTicket) -> E {
    E::ActionCompletedEnvelope {
        run: t.run,
        seq: EventSeq::new(3),
        ticket: t,
        action_abi_digest: WorkflowDigest::from_bytes([42; 32]),
        output: SlotIdx::new(1),
        outcome: vb_storage::DurableActionOutcome::Ready,
        value: Vec::new(),
        encoded_len: 0,
        taint: vb_core::Taint::Clean,
        value_digest: *blake3::hash(&[]).as_bytes(),
    }
}

#[test]
fn only_matching_completion_clears_a_ticket() -> Check {
    let t = ticket();
    let a = analyze_incident_events(&[scheduled(t), completion(t), failed(4)]);
    check_assert_eq!(a.side_effects.len(), 1);
    check_condition!(matches!(
        a.side_effects.first().map(|e| &e.certainty),
        Some(Certainty::Confirmed)
    ));
    let other = ActionTicket {
        fencing_token: 12,
        ..t
    };
    let a = analyze_incident_events(&[scheduled(t), completion(other), failed(4)]);
    check_assert_eq!(a.side_effects.len(), 2);
    check_condition!(matches!(
        a.side_effects.last().map(|e| &e.certainty),
        Some(Certainty::Unknown)
    ));
    Ok(())
}

#[test]
fn matching_failure_is_not_also_unknown_at_cancellation() -> Check {
    let t = ticket();
    let failure = E::ActionFailedEvent {
        run: t.run,
        seq: EventSeq::new(3),
        step: t.step,
        action: t.action,
        attempt: t.attempt,
    };
    let cancel = E::RunCancelled {
        run: t.run,
        seq: EventSeq::new(4),
        attempt: 1,
        reason: None,
    };
    let result = analyze_incident_events(&[scheduled(t), failure, cancel.clone()]);
    check_condition!(
        matches!(result.side_effects.as_slice(), [effect] if matches!(effect.certainty, Certainty::Failed))
    );
    let result = analyze_incident_events(&[scheduled(t), cancel]);
    check_condition!(
        matches!(result.side_effects.as_slice(), [effect] if matches!(effect.certainty, Certainty::Unknown))
    );
    Ok(())
}
