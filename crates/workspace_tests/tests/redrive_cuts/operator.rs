//! Test the summary tracker independently from scalar restore. A newer
//! invocation sequence is not itself evidence for changing run epochs.
use super::{ActionTicket, Arc, E, Plan, Server, TestResult};
use vb_core::{RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::EventSeq;
use vb_storage::recovery::RecoveryError;
use vb_storage::recovery::replay::summary::derive::recover_checkpoint_prefix_summary;

fn rekey(ticket: &mut ActionTicket) {
    ticket.idempotency_key = vb_core::action::compute_step_action_key(
        ticket.run,
        ticket.run_attempt,
        ticket.step,
        ticket.seq,
        ticket.action,
    );
}

fn damage(rows: &mut [E], old: ActionTicket, fault: &str) -> TestResult {
    let Some(
        [
            ..,
            E::StepStarted { step, attempt, .. },
            E::ActionScheduledTicket {
                ticket,
                input,
                output,
                action_abi_digest,
                seq,
                ..
            },
        ],
    ) = rows.get_mut(..)
    else {
        return Err("missing adjacent start and schedule".into());
    };
    match fault {
        "input" => *input = SlotIdx::new(input.get() + 1),
        "output" => *output = SlotIdx::new(output.get() + 1),
        "abi" => *action_abi_digest = WorkflowDigest::from_bytes([77; 32]),
        "run" => ticket.run = RunId::new(old.run.get() + 1),
        "start-step" => *step = StepIdx::ZERO,
        "start-epoch" => *attempt = 1,
        "skipped-epoch" => {
            *attempt = 3;
            ticket.run_attempt = 3;
        }
        "same-epoch" => {
            *attempt = 1;
            ticket.run_attempt = 1;
        }
        "spent" => ticket.attempt = 2,
        "capacity" => ticket.capacity += 1,
        "row-gap" => *seq = EventSeq::new(seq.get() + 1),
        "repeat-sequence" => ticket.seq = old.seq,
        _ => return Err("unknown fault".into()),
    }
    rekey(ticket);
    Ok(())
}

fn rejected(plan: &Plan, rows: &[E], old: ActionTicket, fault: &str) -> TestResult<&'static str> {
    let rejection = recover_checkpoint_prefix_summary(rows, &plan.workflow).err();
    match rejection {
        Some(RecoveryError::NonIdempotentActionBlocked { action, step })
            if fault != "run" && (action, step) == (old.action, old.step) =>
        {
            Ok("blocked")
        }
        Some(RecoveryError::ReplayDivergence { detail, .. })
            if fault == "run" && detail == "action ticket run mismatch" =>
        {
            Ok("wrong-run")
        }
        other => Err(format!("{fault}: unexpected tracker verdict {other:?}").into()),
    }
}

fn replace_failure(plan: &Arc<Plan>, rows: &mut [E], old: ActionTicket) -> TestResult {
    let mut completed = Server::start(plan)?;
    completed.apply("go", 1)?;
    assert_eq!(completed.ticket(), Some(old));
    completed.apply("done", 1)?;
    let mut envelope = completed
        .rows()?
        .into_iter()
        .find(|row| matches!(row, E::ActionCompletedEnvelope { .. }))
        .ok_or("completion")?;
    let failure = rows
        .iter_mut()
        .find(|row| matches!(row, E::ActionFailedEvent { .. }))
        .ok_or("failure")?;
    if let E::ActionCompletedEnvelope { seq, .. } = &mut envelope {
        *seq = failure.seq();
    }
    *failure = envelope;
    Ok(())
}

#[test]
fn operator_requires_the_failed_identity() -> TestResult {
    let plan = Arc::new(Plan::new("line-Now-all")?);
    let mut server = Server::start(&plan)?;
    server.apply("go", 1)?;
    let old = server.ticket().ok_or("pending")?;
    assert_eq!(old.capacity, 2);
    server.apply("give-up", 1)?;
    server.apply("retry", 1)?;
    let mut rows = server.rows()?;
    let Some(E::ActionScheduledTicket { ticket, .. }) = rows.last_mut() else {
        return Err("no redrive".into());
    };
    assert_eq!((ticket.run_attempt, ticket.attempt), (2, 1));
    // The summary accepts gaps in invocation numbers, not in the journal
    // positions of the start and its ticket. Recompute keys for every variant.
    ticket.seq = SeqNo::new(old.seq.get() + 3);
    rekey(ticket);
    assert_eq!(
        recover_checkpoint_prefix_summary(&rows, &plan.workflow)?.actions_scheduled,
        2
    );
    let mut trace = vec![String::from("valid|accepted")];
    for fault in [
        "input",
        "output",
        "abi",
        "run",
        "start-step",
        "start-epoch",
        "skipped-epoch",
        "same-epoch",
        "spent",
        "capacity",
        "row-gap",
        "repeat-sequence",
    ] {
        let mut bad = rows.clone();
        damage(&mut bad, old, fault)?;
        let verdict = rejected(&plan, &bad, old, fault)?;
        trace.push(format!("{fault}|{verdict}"));
    }
    replace_failure(&plan, &mut rows, old)?;
    let verdict = rejected(&plan, &rows, old, "already-completed")?;
    trace.push(format!("already-completed|{verdict}"));
    trace.sort();
    let expected = include_str!("../fixtures/operator_identity.txt")
        .lines()
        .collect::<Vec<_>>();
    assert_eq!(trace, expected);
    Ok(())
}
