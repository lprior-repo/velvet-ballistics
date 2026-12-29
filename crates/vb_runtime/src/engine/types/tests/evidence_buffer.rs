use super::*;

fn event(kind: char) -> Result<EvidenceEvent, String> {
    let step = StepIdx::new(3);
    let slot = SlotIdx::new(1);
    Ok(match kind {
        'S' => EvidenceEvent::StepStarted { step },
        'F' => EvidenceEvent::StepFailed { step },
        'O' => EvidenceEvent::StepSucceeded {
            step,
            output: Some(slot),
        },
        'X' | 'T' => EvidenceEvent::SlotWritten {
            slot,
            value: SlotValue::I64(71),
            taint: Taint::Secret,
            extra: (kind == 'X').then_some(CollectFrameExtra::Finalization {
                run_id: vb_core::RunId::new(17),
                collector_slot: SlotIdx::ZERO,
            }),
        },
        _ => return Err(format!("unknown evidence {kind}")),
    })
}

fn push(buffer: &mut EvidenceCollector, item: EvidenceEvent) -> Result<(), EngineError> {
    match item {
        EvidenceEvent::StepStarted { step } => buffer.push_step_started(step),
        EvidenceEvent::StepFailed { step } => buffer.push_step_failed(step),
        EvidenceEvent::StepSucceeded { step, output } => buffer.push_step_succeeded(step, output),
        EvidenceEvent::SlotWritten {
            slot,
            value,
            taint,
            extra: None,
        } => buffer.push_slot_written_with_taint(slot, value, taint),
        EvidenceEvent::SlotWritten {
            slot,
            value,
            taint,
            extra,
        } => buffer.push_slot_written_with_extra(slot, value, taint, extra),
    }
}

#[test]
fn evidence_buffer_replays_tlc_edges() -> Result<(), String> {
    let rows = include_str!("../../../../tests/fixtures/evidence_buffer.txt");
    check_assert_eq!(rows.lines().count(), 186);
    for row in rows.lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let &[before, op, after, batch, refused] = fields.as_slice() else {
            return Err(row.into());
        };
        let mut buffer = EvidenceCollector::with_capacity(2);
        for kind in before.chars() {
            push(&mut buffer, event(kind)?).map_err(|e| e.to_string())?;
        }
        let (taken, result) = if op == "D" {
            (buffer.drain(), Ok(()))
        } else {
            (
                Vec::new(),
                push(&mut buffer, event(op.parse::<char>().map_err(|_| row)?)?),
            )
        };
        check_assert_eq!(result.is_err(), refused == "TRUE", "{row}");
        if let Err(error) = result {
            check_condition!(matches!(
                (op, error),
                (
                    "X",
                    EngineError::CollectEvidenceCapacityExceeded {
                        capacity: 2,
                        len: 2,
                        ..
                    }
                ) | (
                    "S" | "F" | "O" | "T",
                    EngineError::EvidenceCapacityExceeded {
                        capacity: 2,
                        len: 2,
                        ..
                    }
                )
            ));
        }
        check_assert_eq!(
            taken,
            batch.chars().map(event).collect::<Result<Vec<_>, _>>()?,
            "{row}"
        );
        check_assert_eq!(
            buffer.events,
            after.chars().map(event).collect::<Result<Vec<_>, _>>()?,
            "{row}"
        );
    }
    Ok(())
}
