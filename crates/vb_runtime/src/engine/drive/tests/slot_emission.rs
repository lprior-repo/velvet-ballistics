use super::common::{cn, fin, mkr, mkwf, wuntil};
use crate::engine::drive::{
    DriveState,
    actions::{emit_error_slot_evidence, emit_slot_evidence},
};
use crate::engine::{EvidenceCollector, EvidenceEvent};
use crate::primitives::collect::{CollectFrameExtra, CollectStates};
use vb_core::{
    RunId, SlotIdx, SlotValue, StepIdx, Taint,
    workflow::{CompiledNodeKind, ErrorRouting},
};

#[test]
fn slot_emission_replays_tlc_edges() -> Result<(), Box<dyn std::error::Error>> {
    let rows = include_str!("../../../../tests/fixtures/slot_emission.txt");
    check_assert_eq!(rows.lines().count(), 8);
    let a = SlotIdx::new(2);
    let b = SlotIdx::ZERO;
    let mut wait = wuntil(0, 0);
    wait.routing.error = ErrorRouting::Handler {
        handler: StepIdx::new(1),
        error_slot: Some(a),
    };
    let plan = mkwf(vec![wait, fin(1, 2)], 3, &[0, 2])?;
    for row in rows.lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let &[route, present, writes, gaps, failed] = fields.as_slice() else {
            return Err(row.into());
        };
        let mut frame = mkr(2, 3)?;
        frame.write_slot(b, SlotValue::Bool(true))?;
        if present == "TRUE" {
            frame.write_slot_with_taint(a, SlotValue::I64(-99), Taint::Secret)?;
        }
        let mut state = DriveState::new();
        let mut buffer = EvidenceCollector::new();
        let result = if route == "error" {
            emit_error_slot_evidence(
                &plan,
                &frame,
                &mut buffer,
                plan.node(StepIdx::ZERO).ok_or("missing step")?,
            )
        } else {
            let kind = match route {
                "collect" => CompiledNodeKind::CollectFinish { collector_slot: b },
                "distinct" | "same" => CompiledNodeKind::ReduceNext {
                    iterator_slot: if route == "same" { a } else { b },
                    accumulator: SlotIdx::new(1),
                    body: StepIdx::ZERO,
                    done: StepIdx::new(1),
                },
                _ => return Err(row.into()),
            };
            emit_slot_evidence(
                &frame,
                &mut buffer,
                &CollectStates::new(),
                &cn(1, Some(2), None, kind),
                &mut state,
            )
        };
        check_assert_eq!(result.is_err(), failed == "TRUE", "{row}");
        let report = state.take_evidence_gaps_report();
        check_assert_eq!(report.count, gaps.parse::<u64>()?, "{row}");
        check_assert_eq!(report.last_slot, (gaps == "1").then_some(a), "{row}");
        let expected = writes
            .chars()
            .map(|id| match id {
                'A' => Ok(EvidenceEvent::SlotWritten {
                    slot: a,
                    value: SlotValue::I64(-99),
                    taint: Taint::Secret,
                    extra: (route == "collect").then_some(CollectFrameExtra::Finalization {
                        run_id: RunId::new(1),
                        collector_slot: b,
                    }),
                }),
                'B' => Ok(EvidenceEvent::SlotWritten {
                    slot: b,
                    value: SlotValue::Bool(true),
                    taint: Taint::Clean,
                    extra: None,
                }),
                _ => Err("unexpected slot"),
            })
            .collect::<Result<Vec<_>, _>>()?;
        check_assert_eq!(buffer.drain(), expected, "{row}");
    }
    Ok(())
}
