//! Replay the same durable completion evidence in both passes. Accounting
//! validates metadata, whereas the tail must also decode and publish the value.
use super::*;
use crate::recovery::hydrate::apply_replay_accounting;
use crate::test_assertions::TestResult;
use std::collections::BTreeSet;
use vb_core::RunFrame;

const ROWS: &str = include_str!("../../../tests/fixtures/hydration_envelope.txt");
const RUN: RunId = RunId::new(110);
const STEP: StepIdx = StepIdx::new(1);
const OUTPUT: SlotIdx = SlotIdx::new(1);

fn payload(name: &str) -> TestResult<SlotValue> {
    match name {
        "Null" => Ok(SlotValue::Null),
        "False" => Ok(SlotValue::Bool(false)),
        "Negative" => Ok(SlotValue::I64(-65)),
        _ => Err(format!("unknown value {name}").into()),
    }
}

fn label(name: &str) -> TestResult<Taint> {
    match name {
        "Clean" => Ok(Taint::Clean),
        "Secret" => Ok(Taint::Secret),
        "Derived" => Ok(Taint::DerivedFromSecret),
        _ => Err(format!("unknown taint {name}").into()),
    }
}

fn perturb(event: &mut JournalEvent, case: &str) -> TestResult {
    let JournalEvent::ActionCompletedEnvelope {
        run,
        ticket,
        output,
        value,
        encoded_len,
        value_digest,
        action_abi_digest,
        ..
    } = event
    else {
        return Err("expected completion event".into());
    };
    match case {
        "Ready" | "Repeat" | "ChangedValue" | "ChangedTaint" | "Outside" => (),
        "Run" => *run = RunId::new(111),
        "Key" => ticket.idempotency_key ^= 1,
        "Bounds" => ticket.attempt = 0,
        "Fence" => ticket.fencing_token = 2,
        "Output" => *output = SlotIdx::ZERO,
        "Abi" => *action_abi_digest = sample_digest(0xA2),
        "Length" => {
            *encoded_len = encoded_len
                .checked_add(1)
                .ok_or("encoded length overflow")?
        }
        "Digest" => value_digest[0] ^= 1,
        "Suffix" => {
            value.push(0);
            *encoded_len = u32::try_from(value.len())?;
            *value_digest = *blake3::hash(value).as_bytes();
        }
        _ => return Err(format!("unknown case {case}").into()),
    }
    Ok(())
}

fn events(value: SlotValue, taint: Taint, case: &str) -> TestResult<Vec<JournalEvent>> {
    let ticket = action_ticket(RUN, STEP, ActionId::new(3));
    let mut rows = vec![action_scheduled_ticket_event(
        RUN,
        EventSeq::new(1),
        ticket,
        SlotIdx::ZERO,
        OUTPUT,
    )];
    let complete =
        |seq, v, t| action_completed_envelope_event(RUN, EventSeq::new(seq), ticket, OUTPUT, v, t);
    if matches!(case, "Repeat" | "ChangedValue" | "ChangedTaint") {
        rows.push(complete(2, value, taint)?);
    }
    let v = if case == "ChangedValue" {
        match value {
            SlotValue::Bool(false) => SlotValue::Bool(true),
            SlotValue::I64(-65) => SlotValue::I64(64),
            _ => SlotValue::Bool(true),
        }
    } else {
        value
    };
    let t = match (case, taint) {
        ("ChangedTaint", Taint::Clean) => Taint::Secret,
        ("ChangedTaint", _) => Taint::Clean,
        _ => taint,
    };
    let seq = u64::try_from(rows.len())?
        .checked_add(1)
        .ok_or("event sequence overflow")?;
    let mut event = complete(seq, v, t)?;
    perturb(&mut event, case)?;
    rows.push(event);
    Ok(rows)
}

fn check_verdict(result: Result<u64, RecoveryError>, verdict: &str) -> TestResult {
    let expected = match verdict {
        "Ok" => {
            check_condition!(result? == 2);
            return Ok(());
        }
        "Abi" => {
            check_condition!(
                matches!(result, Err(RecoveryError::ActionAbiMismatch { action_id }) if action_id == ActionId::new(3))
            );
            return Ok(());
        }
        "Run" => "action ticket run mismatch",
        "Key" => "action ticket idempotency key mismatch",
        "Bounds" => "action ticket attempt bounds invalid",
        "Length" => "action completion encoded length mismatch",
        "Digest" => "action completion value digest mismatch",
        "Mismatch" => "action completion envelope does not match schedule ticket",
        "Conflict" => "divergent action completion envelope",
        "Decode" => "slot value decode failed for slot SlotIdx(1)",
        "Outside" => "slot write out of bounds",
        _ => return Err(format!("unknown verdict {verdict}").into()),
    };
    check_condition!(
        matches!(result, Err(RecoveryError::ReplayDivergence { step, ref detail })
        if step == STEP && detail == expected),
        "expected {expected}, got {result:?}"
    );
    Ok(())
}

fn replay(row: &str) -> TestResult {
    let fields: Vec<_> = row.split('|').collect();
    let [mode, input, tag, case, verdict, live, output, taint] = fields.as_slice() else {
        return Err(format!("bad row {row}").into());
    };
    let mut frame = RunFrame::new(RUN, STEP, 2, if *case == "Outside" { 1 } else { 2 })?;
    frame.set_max_parallel_in_flight(1);
    frame.mark_running(STEP)?;
    frame.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(9), Taint::Secret)?;
    let rows = events(payload(input)?, label(tag)?, case)?;
    let abi = [(ActionId::new(3), sample_digest(0xA1))];
    let result = match *mode {
        "Accounting" => apply_replay_accounting(&mut frame, &rows, RUN, &abi),
        "Tail" => apply_tail_events(&mut frame, &rows, &mut ActionReplayTracker::new(), &abi),
        _ => return Err(format!("unknown mode {mode}").into()),
    };
    check_verdict(result, verdict)?;
    check_condition!(frame.parallel_in_flight() == live.parse::<u16>()?);
    check_condition!(frame.max_parallel_in_flight() == 1);
    check_condition!(*frame.read_slot(SlotIdx::ZERO)? == SlotValue::I64(9));
    check_condition!(frame.read_taint(SlotIdx::ZERO)? == Taint::Secret);
    if *output == "Unset" {
        check_condition!(*taint == "Unset");
        check_condition!(frame.step_state(STEP)? == StepState::Running);
        check_condition!(frame.written_slot_count() == 1);
    } else {
        check_condition!(frame.step_state(STEP)? == StepState::Succeeded);
        check_condition!(*frame.read_slot(OUTPUT)? == payload(output)?);
        check_condition!(frame.read_taint(OUTPUT)? == label(taint)?);
    }
    Ok(())
}

#[test]
fn hydration_envelope_model_replays_tlc_seeds() -> TestResult {
    let mut seen = BTreeSet::new();
    for row in ROWS.lines() {
        check_condition!(seen.insert(row.split('|').take(4).collect::<Vec<_>>()));
        replay(row).map_err(|error| format!("{row}: {error}"))?;
    }
    check_condition!(seen.len() == 252, "missing envelope cases: {}", seen.len());
    Ok(())
}
