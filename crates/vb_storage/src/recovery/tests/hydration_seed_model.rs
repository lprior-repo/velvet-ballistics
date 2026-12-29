//! The seed application helpers run after admission. This replay exercises the
//! production transitions, not the decision to authorize a seed.
use super::*;
use std::collections::BTreeSet;

const ROWS: &str = include_str!("../../../tests/fixtures/hydration_seed.txt");
const RUN: RunId = RunId::new(102);

fn expect(result: RecoveryResult<()>, verdict: &str, at: StepIdx) -> TestResult {
    let detail = match verdict {
        "Ok" => return Ok(result?),
        "StepRefused" => "seed step state transition failed",
        "SlotRefused" => "seed slot write out of bounds",
        "PcRefused" => "seed pc out of bounds",
        _ => return Err(format!("unknown verdict {verdict}").into()),
    };
    check_condition!(
        matches!(result, Err(RecoveryError::ReplayDivergence { step, detail: ref why })
        if step == at && why == detail),
        "expected {verdict} at {at:?}, got {result:?}"
    );
    Ok(())
}

fn set_source(frame: &mut RunFrame, step: StepIdx, source: &str) -> TestResult {
    match source {
        "Pending" => (),
        "Running" => frame.mark_running(step)?,
        "Succeeded" => frame.mark_succeeded(step)?,
        "Failed" => frame.mark_failed(step)?,
        "Skipped" => frame.mark_skipped(step)?,
        "Cancelled" => frame.mark_cancelled(step)?,
        "Waiting" => {
            frame.mark_running(step)?;
            frame.mark_waiting(step)?;
        }
        "Asking" => {
            frame.mark_running(step)?;
            frame.mark_asking(step)?;
        }
        _ => return Err(format!("unknown source {source}").into()),
    }
    check_condition!(format!("{:?}", frame.step_state(step)?) == source);
    Ok(())
}

fn step_case(source: &str, wanted: &str, index: u16, after: &str, verdict: &str) -> TestResult {
    let mut frame = RunFrame::new(RUN, StepIdx::ZERO, 2, 0)?;
    let target = StepIdx::new(index);
    let observed = StepIdx::new(index.min(1));
    let other = StepIdx::new(u16::from(observed == StepIdx::ZERO));
    set_source(&mut frame, observed, source)?;
    let state = match wanted {
        "Running" => RecoveredStepState::Running,
        "Succeeded" => RecoveredStepState::Succeeded,
        "Failed" => RecoveredStepState::Failed,
        "Waiting" => RecoveredStepState::Waiting,
        "Asking" => RecoveredStepState::Asking,
        _ => return Err(format!("unknown state {wanted}").into()),
    };
    // An error leaves the earlier entry applied but must not process the suffix.
    let entries = [
        RecoveredStepEntry {
            step: other,
            state: RecoveredStepState::Running,
        },
        RecoveredStepEntry {
            step: target,
            state,
        },
        RecoveredStepEntry {
            step: other,
            state: RecoveredStepState::Succeeded,
        },
    ];
    expect(
        apply_seed_step_states(&mut frame, &entries),
        verdict,
        target,
    )?;
    check_condition!(format!("{:?}", frame.step_state(observed)?) == after);
    let expected = if verdict == "Ok" {
        StepState::Succeeded
    } else {
        StepState::Running
    };
    check_condition!(frame.step_state(other)? == expected);
    check_condition!(frame.pc() == StepIdx::ZERO);
    Ok(())
}

fn payload(tag: &str) -> TestResult<(SlotValue, Taint)> {
    Ok(match tag {
        "Clean" => (SlotValue::Null, Taint::Clean),
        "Secret" => (SlotValue::Bool(false), Taint::Secret),
        "Derived" => (SlotValue::I64(-65), Taint::DerivedFromSecret),
        _ => return Err(format!("unknown slot payload {tag}").into()),
    })
}

fn slot_case(width: u16, wanted: &str, index: u16, after: &str, verdict: &str) -> TestResult {
    let mut frame = RunFrame::new(RUN, StepIdx::ZERO, 1, width)?;
    let mut entries = Vec::new();
    let mut expected = vec![None; usize::from(width)];
    if width > 0 {
        entries.push(RecoveredSlotEntry {
            slot: SlotIdx::ZERO,
            value: SlotValue::I64(7),
            taint: Taint::Secret,
        });
        *expected.first_mut().ok_or("missing initial slot")? =
            Some((SlotValue::I64(7), Taint::Secret));
    }
    let (value, taint) = payload(wanted)?;
    entries.push(RecoveredSlotEntry {
        slot: SlotIdx::new(index),
        value,
        taint,
    });
    if after != "Unchanged" {
        *expected
            .get_mut(usize::from(index))
            .ok_or("invalid model write")? = Some(payload(after)?);
    } else if width > 0 {
        entries.push(RecoveredSlotEntry {
            slot: SlotIdx::ZERO,
            value: SlotValue::Null,
            taint: Taint::Clean,
        });
    }
    expect(
        apply_seed_slots(&mut frame, &entries),
        verdict,
        StepIdx::ZERO,
    )?;
    for i in 0..width {
        let slot = SlotIdx::new(i);
        match *expected
            .get(usize::from(i))
            .ok_or("missing expected slot")?
        {
            Some((value, taint)) => {
                check_condition!(*frame.read_slot(slot)? == value);
                check_condition!(frame.read_taint(slot)? == taint);
            }
            None => check_condition!(
                matches!(frame.read_slot(slot), Err(vb_core::CoreError::SlotUninitialized { slot: at }) if slot == at)
            ),
        }
    }
    check_condition!(frame.pc() == StepIdx::ZERO);
    Ok(())
}

fn replay(row: &str) -> TestResult {
    let fields: Vec<_> = row.split('|').collect();
    let [kind, source, wanted, index, after, verdict] = fields.as_slice() else {
        return Err(format!("bad row {row}").into());
    };
    let index = index.parse()?;
    match *kind {
        "Step" => step_case(source, wanted, index, after, verdict),
        "Slot" => slot_case(source.parse()?, wanted, index, after, verdict),
        "Pc" if *wanted == "Move" => {
            let mut frame = RunFrame::new(RUN, StepIdx::new(source.parse()?), 2, 0)?;
            let pc = StepIdx::new(index);
            expect(apply_seed_pc(&mut frame, pc), verdict, pc)?;
            check_condition!(frame.pc().get().to_string() == *after);
            check_condition!(frame.states_snapshot() == [StepState::Pending; 2]);
            Ok(())
        }
        _ => Err(format!("unknown seed {row}").into()),
    }
}

#[test]
fn hydration_seed_model_replays_tlc_seeds() -> TestResult {
    let mut seen = BTreeSet::new();
    for row in ROWS.lines() {
        check_condition!(seen.insert(row.split('|').take(4).collect::<Vec<_>>()));
        replay(row).map_err(|error| format!("{row}: {error}"))?;
    }
    check_condition!(seen.len() == 204, "missing seed cases: {}", seen.len());
    Ok(())
}
