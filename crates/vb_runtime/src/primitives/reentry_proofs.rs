#![forbid(unsafe_code)]

#[cfg(kani)]
pub mod reentry_harnesses {
    use vb_core::errors::{EngineError, InvariantKind};
    use vb_core::frame::{RunFrame, StepState};
    use vb_core::ids::{SlotIdx, StepIdx};
    use vb_core::value::SlotValue;
    use vb_core::value_store::ValueStore;

    use crate::primitives::collect::{CollectStates, collect_next, collect_page};
    use crate::primitives::for_each::for_each_next;
    use crate::primitives::reduce::reduce_next;
    use crate::primitives::repeat::{repeat_attempt, repeat_check};

    fn fresh_frame(step_count: u16, slot_count: u16) -> RunFrame {
        RunFrame::new(
            vb_core::ids::RunId::new(1),
            StepIdx::ZERO,
            step_count,
            slot_count,
        )
        .unwrap()
    }

    fn list_in_slot(
        run: &mut RunFrame,
        store: &mut ValueStore,
        slot: SlotIdx,
        items: Vec<SlotValue>,
    ) {
        let id = store.insert_list(items.into_boxed_slice()).unwrap();
        run.write_slot(slot, SlotValue::List(id)).unwrap();
    }

    #[kani::proof]
    fn for_each_next_reentry() {
        let mut run = fresh_frame(4, 8);
        let mut store = ValueStore::new();

        let iterator_slot = SlotIdx::new(0);
        let output_slot = SlotIdx::new(1);
        let body = StepIdx::new(1);
        let done = StepIdx::new(2);

        list_in_slot(
            &mut run,
            &mut store,
            iterator_slot,
            vec![SlotValue::I64(7), SlotValue::I64(8)],
        );

        let body_step = StepIdx::new(1);

        let body_state: StepState = kani::any();
        kani::cover!(
            body_state == StepState::Succeeded,
            "for_each_next re-entry with Succeeded body state"
        );
        kani::cover!(
            body_state == StepState::Pending,
            "for_each_next re-entry with Pending body state"
        );
        kani::cover!(
            body_state == StepState::Running,
            "for_each_next re-entry with Running body state"
        );
        kani::cover!(
            body_state == StepState::Failed,
            "for_each_next re-entry with Failed body state"
        );

        run.mark_running(body_step).unwrap();
        match body_state {
            StepState::Pending => {
                run.mark_pending(body_step).unwrap();
            }
            StepState::Running => {
                run.mark_running(body_step).unwrap();
            }
            StepState::Succeeded => {
                run.mark_succeeded(body_step).unwrap();
            }
            StepState::Failed => {
                run.mark_failed(body_step).unwrap();
            }
            StepState::Skipped => {
                run.mark_skipped(body_step).unwrap();
            }
            StepState::Waiting => {
                run.mark_waiting(body_step).unwrap();
            }
            StepState::Asking => {
                run.mark_asking(body_step).unwrap();
            }
            StepState::Cancelled => {
                run.mark_cancelled(body_step).unwrap();
            }
            _ => {}
        }

        let result = for_each_next(
            &mut run,
            &mut store,
            iterator_slot,
            body,
            done,
            Some(output_slot),
        );

        match result {
            Ok(vb_core::EngineSignal::Continue) => {
                let state = run.step_state(body_step);
                kani::assert(
                    state.is_ok(),
                    "step_state should be readable after for_each_next",
                );
            }
            Err(EngineError::InternalInvariantViolation { reason }) => {
                kani::assert(
                    reason != InvariantKind::InvalidStateTransition,
                    "for_each_next re-entry should not fail with invalid_state_transition",
                );
            }
            _ => {}
        }
    }

    #[kani::proof]
    fn reduce_next_reentry() {
        let mut run = fresh_frame(4, 8);
        let mut store = ValueStore::new();

        let iterator_slot = SlotIdx::new(0);
        let accumulator = SlotIdx::new(1);
        let output_slot = SlotIdx::new(2);
        let body = StepIdx::new(1);
        let done = StepIdx::new(2);

        list_in_slot(
            &mut run,
            &mut store,
            iterator_slot,
            vec![SlotValue::I64(5), SlotValue::I64(6)],
        );

        let body_step = StepIdx::new(1);

        let body_state: StepState = kani::any();
        kani::cover!(
            body_state == StepState::Succeeded,
            "reduce_next re-entry with Succeeded body state"
        );
        kani::cover!(
            body_state == StepState::Pending,
            "reduce_next re-entry with Pending body state"
        );

        run.mark_running(body_step).unwrap();
        match body_state {
            StepState::Pending => {
                run.mark_pending(body_step).unwrap();
            }
            StepState::Running => {
                run.mark_running(body_step).unwrap();
            }
            StepState::Succeeded => {
                run.mark_succeeded(body_step).unwrap();
            }
            StepState::Failed => {
                run.mark_failed(body_step).unwrap();
            }
            StepState::Skipped => {
                run.mark_skipped(body_step).unwrap();
            }
            StepState::Waiting => {
                run.mark_waiting(body_step).unwrap();
            }
            StepState::Asking => {
                run.mark_asking(body_step).unwrap();
            }
            StepState::Cancelled => {
                run.mark_cancelled(body_step).unwrap();
            }
            _ => {}
        }

        let result = reduce_next(
            &mut run,
            &mut store,
            iterator_slot,
            accumulator,
            body,
            done,
            Some(output_slot),
        );

        match result {
            Ok(vb_core::EngineSignal::Continue) => {
                let state = run.step_state(body_step);
                kani::assert(
                    state.is_ok(),
                    "step_state should be readable after reduce_next",
                );
            }
            Err(EngineError::InternalInvariantViolation { reason }) => {
                kani::assert(
                    reason != InvariantKind::InvalidStateTransition,
                    "reduce_next re-entry should not fail with invalid_state_transition",
                );
            }
            _ => {}
        }
    }

    #[kani::proof]
    fn collect_next_reentry() {
        let mut run = fresh_frame(4, 8);
        let mut store = ValueStore::new();
        let mut states = CollectStates::new();

        let collector_slot = SlotIdx::new(0);
        let body = StepIdx::new(1);
        let done = StepIdx::new(2);

        let source = SlotIdx::new(3);
        list_in_slot(
            &mut run,
            &mut store,
            source,
            vec![
                SlotValue::I64(10),
                SlotValue::I64(20),
                SlotValue::I64(30),
                SlotValue::I64(40),
            ],
        );

        let start_result = crate::primitives::collect::collect_start(
            &mut run,
            &mut store,
            &mut states,
            source,
            100,
            2,
            body,
            done,
            Some(collector_slot),
            None,
        );

        if start_result.is_err() {
            return;
        }

        let body_step = StepIdx::new(1);

        let body_state: StepState = kani::any();
        kani::cover!(
            body_state == StepState::Succeeded,
            "collect_next re-entry with Succeeded body state"
        );

        run.mark_running(body_step).unwrap();
        match body_state {
            StepState::Pending => {
                run.mark_pending(body_step).unwrap();
            }
            StepState::Running => {
                run.mark_running(body_step).unwrap();
            }
            StepState::Succeeded => {
                run.mark_succeeded(body_step).unwrap();
            }
            StepState::Failed => {
                run.mark_failed(body_step).unwrap();
            }
            StepState::Skipped => {
                run.mark_skipped(body_step).unwrap();
            }
            StepState::Waiting => {
                run.mark_waiting(body_step).unwrap();
            }
            StepState::Asking => {
                run.mark_asking(body_step).unwrap();
            }
            StepState::Cancelled => {
                run.mark_cancelled(body_step).unwrap();
            }
            _ => {}
        }

        let result = collect_next(
            &mut run,
            &mut store,
            &mut states,
            collector_slot,
            body,
            done,
        );

        match result {
            Ok(vb_core::EngineSignal::Continue) => {
                let state = run.step_state(body_step);
                kani::assert(
                    state.is_ok(),
                    "step_state should be readable after collect_next",
                );
            }
            Err(EngineError::InternalInvariantViolation { reason }) => {
                kani::assert(
                    reason != InvariantKind::InvalidStateTransition,
                    "collect_next re-entry should not fail with invalid_state_transition",
                );
            }
            _ => {}
        }
    }

    #[kani::proof]
    fn collect_page_reentry() {
        let mut run = fresh_frame(4, 8);
        let mut store = ValueStore::new();
        let mut states = CollectStates::new();

        let collector_slot = SlotIdx::new(0);
        let body = StepIdx::new(1);
        let done = StepIdx::new(2);

        let source = SlotIdx::new(3);
        list_in_slot(
            &mut run,
            &mut store,
            source,
            vec![SlotValue::I64(10), SlotValue::I64(20)],
        );

        let _ = crate::primitives::collect::collect_start(
            &mut run,
            &mut store,
            &mut states,
            source,
            100,
            2,
            body,
            done,
            Some(collector_slot),
            None,
        );

        let body_step = StepIdx::new(1);

        let body_state: StepState = kani::any();
        kani::cover!(
            body_state == StepState::Succeeded,
            "collect_page re-entry with Succeeded body state"
        );

        run.mark_running(body_step).unwrap();
        match body_state {
            StepState::Pending => {
                run.mark_pending(body_step).unwrap();
            }
            StepState::Running => {
                run.mark_running(body_step).unwrap();
            }
            StepState::Succeeded => {
                run.mark_succeeded(body_step).unwrap();
            }
            StepState::Failed => {
                run.mark_failed(body_step).unwrap();
            }
            StepState::Skipped => {
                run.mark_skipped(body_step).unwrap();
            }
            StepState::Waiting => {
                run.mark_waiting(body_step).unwrap();
            }
            StepState::Asking => {
                run.mark_asking(body_step).unwrap();
            }
            StepState::Cancelled => {
                run.mark_cancelled(body_step).unwrap();
            }
            _ => {}
        }

        let result = collect_page(
            &mut run,
            &mut store,
            &mut states,
            collector_slot,
            body,
            done,
        );

        match result {
            Ok(vb_core::EngineSignal::Continue) => {
                let state = run.step_state(body_step);
                kani::assert(
                    state.is_ok(),
                    "step_state should be readable after collect_page",
                );
            }
            Err(EngineError::InternalInvariantViolation { reason }) => {
                kani::assert(
                    reason != InvariantKind::InvalidStateTransition,
                    "collect_page re-entry should not fail with invalid_state_transition",
                );
            }
            _ => {}
        }
    }

    #[kani::proof]
    fn repeat_attempt_reentry() {
        let mut run = fresh_frame(4, 8);

        let attempt_slot = SlotIdx::new(0);
        let body = StepIdx::new(1);
        let done = StepIdx::new(2);

        let packed: i64 = (3_i64 << 32) | 1_i64;
        run.write_slot(attempt_slot, SlotValue::I64(packed))
            .unwrap();

        let body_step = StepIdx::new(1);

        let body_state: StepState = kani::any();
        kani::cover!(
            body_state == StepState::Succeeded,
            "repeat_attempt re-entry with Succeeded body state"
        );

        run.mark_running(body_step).unwrap();
        match body_state {
            StepState::Pending => {
                run.mark_pending(body_step).unwrap();
            }
            StepState::Running => {
                run.mark_running(body_step).unwrap();
            }
            StepState::Succeeded => {
                run.mark_succeeded(body_step).unwrap();
            }
            StepState::Failed => {
                run.mark_failed(body_step).unwrap();
            }
            StepState::Skipped => {
                run.mark_skipped(body_step).unwrap();
            }
            StepState::Waiting => {
                run.mark_waiting(body_step).unwrap();
            }
            StepState::Asking => {
                run.mark_asking(body_step).unwrap();
            }
            StepState::Cancelled => {
                run.mark_cancelled(body_step).unwrap();
            }
            _ => {}
        }

        let result = repeat_attempt(&mut run, attempt_slot, body, done);

        match result {
            Ok(vb_core::EngineSignal::Continue) => {
                let state = run.step_state(body_step);
                kani::assert(
                    state.is_ok(),
                    "step_state should be readable after repeat_attempt",
                );
            }
            Err(EngineError::InternalInvariantViolation { reason }) => {
                kani::assert(
                    reason != InvariantKind::InvalidStateTransition,
                    "repeat_attempt re-entry should not fail with invalid_state_transition",
                );
            }
            _ => {}
        }
    }

    #[kani::proof]
    fn repeat_check_reentry() {
        let mut run = fresh_frame(4, 8);

        let attempt_slot = SlotIdx::new(0);
        let done = StepIdx::new(2);
        let next_body = StepIdx::new(1);

        let packed: i64 = (3_i64 << 32) | 1_i64;
        run.write_slot(attempt_slot, SlotValue::I64(packed))
            .unwrap();

        let body_step = StepIdx::new(1);

        let body_state: StepState = kani::any();
        kani::cover!(
            body_state == StepState::Succeeded,
            "repeat_check re-entry with Succeeded body state"
        );

        run.mark_running(body_step).unwrap();
        match body_state {
            StepState::Pending => {
                run.mark_pending(body_step).unwrap();
            }
            StepState::Running => {
                run.mark_running(body_step).unwrap();
            }
            StepState::Succeeded => {
                run.mark_succeeded(body_step).unwrap();
            }
            StepState::Failed => {
                run.mark_failed(body_step).unwrap();
            }
            StepState::Skipped => {
                run.mark_skipped(body_step).unwrap();
            }
            StepState::Waiting => {
                run.mark_waiting(body_step).unwrap();
            }
            StepState::Asking => {
                run.mark_asking(body_step).unwrap();
            }
            StepState::Cancelled => {
                run.mark_cancelled(body_step).unwrap();
            }
            _ => {}
        }

        let result = repeat_check(&mut run, attempt_slot, done, Some(next_body), StepIdx::ZERO);

        match result {
            Ok(vb_core::EngineSignal::Continue) => {
                let state = run.step_state(body_step);
                kani::assert(
                    state.is_ok(),
                    "step_state should be readable after repeat_check",
                );
            }
            Err(EngineError::InternalInvariantViolation { reason }) => {
                kani::assert(
                    reason != InvariantKind::InvalidStateTransition,
                    "repeat_check re-entry should not fail with invalid_state_transition",
                );
            }
            _ => {}
        }
    }
}
