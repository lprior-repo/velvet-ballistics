#![forbid(unsafe_code)]

use super::common::{collect_start, fin, mkr, mkwf, mkwfc, setc, ws};
use crate::engine::drive::{DriveState, drive_deterministic_full, emit_slot_evidence};
use crate::engine::types::{EvidenceCollector, RetryPolicy, RuntimeEngineError};
use crate::primitives::collect::{CollectPaginationState, CollectStates};
use vb_core::capability::CapabilitySet;
use vb_core::engine::StepBudget;
use vb_core::errors::EngineError;
use vb_core::frame::StepState;
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::value::{ConstValue, SlotValue};
use vb_core::value_store::ValueStore;
use vb_core::workflow::CompiledNodeKind;

#[cfg(test)]
mod tests {
    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn re_011_evidence_capacity_overflow_does_not_mark_step_succeeded() -> Result<(), String> {
        let wf = mkwf(
            vec![collect_start(0, 0, 1, 1, 2), fin(1, 1), fin(2, 1)],
            2,
            &[0],
        )?;
        let mut run = mkr(3, 2)?;
        let mut store = ValueStore::new();
        let source_page: Box<[SlotValue]> = Box::from([SlotValue::I64(10), SlotValue::I64(20)]);
        let source_list_id = store.insert_list(source_page).map_err(|e| format!("{e}"))?;
        run.write_slot(SlotIdx::new(0), SlotValue::List(source_list_id))
            .map_err(|e| format!("{e}"))?;
        let mut budget = StepBudget::new(10);
        let mut ev = EvidenceCollector::with_capacity(1);
        let mut cs = CollectStates::new();
        cs.upsert(CollectPaginationState {
            run_id: run.run_id(),
            collector_slot: SlotIdx::new(1),
            source: source_list_id,
            current_page: source_list_id,
            cursor: 0,
            page_size: 1,
            item_count: 2,
            limit: 100,
            time_limit_ms: None,
            start_millis: 0,
        })
        .map_err(|e| format!("{e}"))?;

        let result = drive_deterministic_full(
            &wf,
            &mut run,
            &mut budget,
            &mut store,
            &[],
            RetryPolicy::NEVER,
            &mut ev,
            &mut cs,
            &CapabilitySet::empty(),
            1,
        );

        let err = match result {
            Ok(sig) => {
                return Err(format!(
                    "RE-011: drive returned Ok({sig:?}); expected Err(CollectEvidenceCapacityExceeded)"
                ));
            }
            Err(e) => e,
        };
        match err {
            RuntimeEngineError::Core(EngineError::CollectEvidenceCapacityExceeded {
                run_id,
                slot,
                capacity,
                ..
            }) => {
                if run_id != run.run_id() {
                    return Err(format!(
                        "RE-011: capacity error carries wrong run_id: {run_id:?}"
                    ));
                }
                if slot != SlotIdx::new(1) {
                    return Err(format!(
                        "RE-011: capacity error carries wrong slot: {slot:?}"
                    ));
                }
                if capacity != 1 {
                    return Err(format!(
                        "RE-011: capacity error carries wrong capacity: {capacity}"
                    ));
                }
            }
            other => {
                return Err(format!("RE-011: unexpected drive error variant: {other:?}"));
            }
        }

        let step_state = run
            .step_state(StepIdx::new(0))
            .map_err(|e| format!("{e}"))?;
        match step_state {
            StepState::Succeeded => Err(format!(
                "RE-011: step 0 marked Succeeded despite capacity overflow (half-committed state)"
            )),
            StepState::Running => Ok(()),
            other => Err(format!(
                "RE-011: step 0 in unexpected state {other:?}; expected Running (pre-success, fail-closed)"
            )),
        }
    }

    #[test]
    fn re_004_emit_slot_evidence_records_gap_on_read_slot_error() -> Result<(), String> {
        let run = mkr(1, 2)?;
        let mut evidence = EvidenceCollector::new();
        let collect_states = CollectStates::new();
        let mut drive_state = DriveState::new();

        let node = collect_start(0, 0, 0, 0, 0);

        let result = emit_slot_evidence(
            &run,
            &mut evidence,
            &collect_states,
            &node,
            &mut drive_state,
        );
        if let Err(e) = result {
            return Err(format!(
                "RE-004: emit_slot_evidence must NOT propagate read_slot errors as gaps; got {e:?}"
            ));
        }

        if drive_state.evidence_gaps() != 1 {
            return Err(format!(
                "RE-004: record_evidence_gap must increment to 1; got {}",
                drive_state.evidence_gaps()
            ));
        }
        if !evidence.is_empty() {
            let events = evidence.drain();
            return Err(format!(
                "RE-004: no evidence must be emitted on a gap; got {events:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn re_004_emit_slot_evidence_records_gap_on_output_read_slot_error() -> Result<(), String> {
        let run = mkr(1, 2)?;
        let mut evidence = EvidenceCollector::new();
        let collect_states = CollectStates::new();
        let mut drive_state = DriveState::new();

        let node = setc(0, 0, 0, 0);

        let result = emit_slot_evidence(
            &run,
            &mut evidence,
            &collect_states,
            &node,
            &mut drive_state,
        );
        if let Err(e) = result {
            return Err(format!(
                "RE-004: emit_slot_evidence must NOT propagate read_slot errors as gaps; got {e:?}"
            ));
        }
        if drive_state.evidence_gaps() != 1 {
            return Err(format!(
                "RE-004: record_evidence_gap must increment to 1 on output-branch read failure; got {}",
                drive_state.evidence_gaps()
            ));
        }
        if !evidence.is_empty() {
            let events = evidence.drain();
            return Err(format!(
                "RE-004: no evidence must be emitted on a gap (output branch); got {events:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn re_004_emit_slot_evidence_does_not_record_gap_on_success() -> Result<(), String> {
        let mut run = mkr(1, 1)?;
        ws(&mut run, 0, SlotValue::I64(42))?;
        let mut evidence = EvidenceCollector::new();
        let collect_states = CollectStates::new();
        let mut drive_state = DriveState::new();

        let node = setc(0, 0, 0, 0);
        emit_slot_evidence(
            &run,
            &mut evidence,
            &collect_states,
            &node,
            &mut drive_state,
        )
        .map_err(|e| format!("RE-004: happy path must not error: {e:?}"))?;

        if drive_state.evidence_gaps() != 0 {
            return Err(format!(
                "RE-004: happy path must not record a gap; got {}",
                drive_state.evidence_gaps()
            ));
        }
        if evidence.is_empty() {
            return Err("RE-004: happy path must emit SlotWritten evidence".into());
        }
        Ok(())
    }

    #[test]
    fn drive_returns_ok_signal_when_no_evidence_gaps_recorded() -> Result<(), String> {
        let wf = mkwfc(
            vec![setc(0, 0, 0, 1), fin(1, 0)],
            1,
            vec![ConstValue::I64(7)],
            &[],
        )?;
        let mut run = mkr(2, 1)?;
        let mut store = ValueStore::new();
        let mut budget = StepBudget::new(10);
        let mut ev = EvidenceCollector::new();
        let mut cs = CollectStates::new();

        let result = drive_deterministic_full(
            &wf,
            &mut run,
            &mut budget,
            &mut store,
            &[],
            RetryPolicy::NEVER,
            &mut ev,
            &mut cs,
            &CapabilitySet::empty(),
            1,
        );

        match result {
            Ok(crate::engine::types::RuntimeSignal::Finished(slot_value)) => {
                if slot_value != SlotValue::I64(7) {
                    return Err(format!(
                        "RE-004-obs: zero-gap drive must return Finished with the constant value; got {slot_value:?}"
                    ));
                }
                Ok(())
            }
            Ok(other) => Err(format!(
                "RE-004-obs: zero-gap drive must return Ok(Finished); got Ok({other:?})"
            )),
            Err(e) => Err(format!(
                "RE-004-obs: zero-gap drive must NOT return Err; got {e:?}"
            )),
        }
    }

    #[test]
    fn drive_returns_evidence_gaps_recorded_when_at_least_one_gap() -> Result<(), String> {
        let nop_node = node(
            StepIdx::new(0),
            CompiledNodeKind::Nop,
            Some(SlotIdx::new(1)),
            Some(StepIdx::new(1)),
        );
        let wf = mkwfc(
            vec![nop_node, setc(1, 0, 0, 2), fin(2, 0)],
            2,
            vec![ConstValue::I64(7)],
            &[1],
        )?;
        let mut run = mkr(3, 2)?;
        let mut store = ValueStore::new();
        let mut budget = StepBudget::new(10);
        let mut ev = EvidenceCollector::new();
        let mut cs = CollectStates::new();

        let result = drive_deterministic_full(
            &wf,
            &mut run,
            &mut budget,
            &mut store,
            &[],
            RetryPolicy::NEVER,
            &mut ev,
            &mut cs,
            &CapabilitySet::empty(),
            1,
        );

        match result {
            Err(RuntimeEngineError::EvidenceGapsRecorded { count, last_slot }) => {
                if count != 1 {
                    return Err(format!("RE-004-obs: gap count must be 1; got {count}"));
                }
                if last_slot != Some(SlotIdx::new(1)) {
                    return Err(format!(
                        "RE-004-obs: last_slot must be Some(SlotIdx(1)); got {last_slot:?}"
                    ));
                }
                Ok(())
            }
            Ok(other) => Err(format!(
                "RE-004-obs: gap drive must NOT return Ok; got Ok({other:?})"
            )),
            Err(other) => Err(format!(
                "RE-004-obs: gap drive must return Err(EvidenceGapsRecorded); got {other:?}"
            )),
        }
    }

    #[test]
    fn drive_state_take_evidence_gaps_report_returns_count_and_last_slot() {
        let mut state = DriveState::new();

        state.record_evidence_gap(SlotIdx::new(0));
        let report = state.take_evidence_gaps_report();
        if report.count != 1 {
            panic!("expected count=1 after first gap; got {}", report.count);
        }
        if report.last_slot != Some(SlotIdx::new(0)) {
            panic!(
                "expected last_slot=Some(0) after first gap; got {:?}",
                report.last_slot
            );
        }

        state.record_evidence_gap(SlotIdx::new(2));
        state.record_evidence_gap(SlotIdx::new(2));
        let report = state.take_evidence_gaps_report();
        if report.count != 2 {
            panic!("expected count=2 after two more gaps; got {}", report.count);
        }
        if report.last_slot != Some(SlotIdx::new(2)) {
            panic!(
                "expected last_slot=Some(2) after two more gaps; got {:?}",
                report.last_slot
            );
        }

        let report = state.take_evidence_gaps_report();
        assert_eq!(report.count, 0);
        assert_eq!(report.last_slot, None);
    }

    #[test]
    fn evidence_gaps_recorded_runtime_code_is_stable() {
        let error = RuntimeEngineError::EvidenceGapsRecorded {
            count: 3,
            last_slot: Some(SlotIdx::new(5)),
        };
        assert_eq!(
            error.runtime_code(),
            Some(RuntimeEngineError::EVIDENCE_GAPS_RECORDED_RUNTIME_CODE)
        );
        assert_eq!(
            RuntimeEngineError::EVIDENCE_GAPS_RECORDED_RUNTIME_CODE,
            "EVIDENCE_GAPS_RECORDED"
        );
    }
}
