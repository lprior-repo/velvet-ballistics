#![forbid(unsafe_code)]

#[cfg(kani)]
pub mod reentry_harnesses {
    use vb_core::frame::{RunFrame, StepState};
    use vb_core::ids::{RunId, SlotIdx, StepIdx};
    use vb_core::value::{SlotValue, Taint};
    use vb_core::value_store::ValueStore;
    use vb_core::{EngineError, EngineSignal};

    use crate::primitives::collect::{CollectStates, collect_next, collect_page, collect_start};
    use crate::primitives::for_each::for_each_next;
    use crate::primitives::helpers::{build_iterator_state, decode_iterator_state};
    use crate::primitives::reduce::reduce_next;
    use crate::primitives::repeat::{repeat_attempt, repeat_check};

    const STATE: SlotIdx = SlotIdx::new(0);
    const OUTPUT: SlotIdx = SlotIdx::new(1);
    const SOURCE: SlotIdx = SlotIdx::new(2);
    const BODY: StepIdx = StepIdx::new(1);
    const DONE: StepIdx = StepIdx::new(2);

    // A three-step frame uses three slots, and the iterator and page
    // fixtures allocate at most three lists. Four iterations cover each
    // traversal and its exit. The two-page fixture has four source items,
    // so that fixture allows one extra iteration.
    fn frame() -> RunFrame {
        let Ok(run) = RunFrame::new(RunId::new(kani::any()), StepIdx::ZERO, 3, 3) else {
            panic!("three-step frame")
        };
        run
    }

    fn seed_body(run: &mut RunFrame) -> StepState {
        // Running -> Pending is invalid, so leave a fresh Pending step alone.
        let state: StepState = kani::any();
        if state != StepState::Pending {
            assert!(run.mark_running(BODY).is_ok());
            let marked = match state {
                StepState::Succeeded => run.mark_succeeded(BODY),
                StepState::Failed => run.mark_failed(BODY),
                StepState::Skipped => run.mark_skipped(BODY),
                StepState::Waiting => run.mark_waiting(BODY),
                StepState::Asking => run.mark_asking(BODY),
                StepState::Cancelled => run.mark_cancelled(BODY),
                StepState::Running => Ok(()),
                _ => panic!("unknown step state"),
            };
            assert!(marked.is_ok());
        }
        assert!(matches!(run.step_state(BODY),Ok(v) if v == state));
        state
    }

    fn check_entry(
        run: &RunFrame,
        before: StepState,
        executed: u64,
        result: Result<EngineSignal, EngineError>,
    ) {
        assert!(matches!(result, Ok(EngineSignal::Continue)));
        assert_eq!(run.pc(), BODY);
        assert_eq!(run.executed(), executed + 1);
        let expected = if before == StepState::Succeeded {
            StepState::Pending
        } else {
            before
        };
        assert!(matches!(run.step_state(BODY),Ok(v) if v == expected));
    }

    fn iterator() -> (RunFrame, ValueStore, vb_core::ListId) {
        let mut run = frame();
        let mut store = ValueStore::new();
        let Ok(list) = store.insert_list([SlotValue::I64(7), SlotValue::I64(8)]) else {
            panic!("two items")
        };
        let Ok(state) = build_iterator_state(list, 1) else {
            panic!("cursor for second item")
        };
        let Ok(id) = store.insert_list(state) else {
            panic!("iterator state")
        };
        assert!(run.write_slot(STATE, SlotValue::List(id)).is_ok());
        (run, store, list)
    }

    fn check_advanced_cursor(run: &RunFrame, store: &ValueStore, source: vb_core::ListId) {
        let Ok(SlotValue::List(id)) = run.read_slot(STATE) else {
            panic!("missing published cursor")
        };
        let Ok(tokens) = store.list(*id) else {
            panic!("invalid cursor handle")
        };
        assert!(matches!(decode_iterator_state(tokens), Ok((list, 2)) if list == source));
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn for_each_next_reentry() {
        let (mut run, mut store, source) = iterator();
        let before = seed_body(&mut run);
        let result = for_each_next(&mut run, &mut store, STATE, BODY, DONE, Some(OUTPUT));
        check_entry(&run, before, 0, result);
        check_advanced_cursor(&run, &store, source);
        assert!(matches!(run.read_slot(OUTPUT), Ok(SlotValue::I64(8))));
        assert!(matches!(run.read_taint(OUTPUT), Ok(Taint::Clean)));
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn reduce_next_reentry() {
        let (mut run, mut store, source) = iterator();
        let before = seed_body(&mut run);
        let result = reduce_next(
            &mut run,
            &mut store,
            STATE,
            SOURCE,
            BODY,
            DONE,
            Some(OUTPUT),
        );
        check_entry(&run, before, 0, result);
        check_advanced_cursor(&run, &store, source);
        assert!(matches!(run.read_slot(OUTPUT), Ok(SlotValue::I64(8))));
    }

    // Keep the uninitialized accumulator case above. Also exercise a live
    // accumulator and both iterator labels through the real reducer.
    #[kani::proof]
    #[kani::unwind(4)]
    fn reduce_reentry_preserves_accumulator_and_label() {
        let (mut run, mut store, source) = iterator();
        let accumulator = SlotValue::I64(kani::any());
        let label = if kani::any() {
            Taint::Secret
        } else {
            Taint::Clean
        };
        assert!(run.write_slot(SOURCE, accumulator).is_ok());
        assert!(run.write_taint(STATE, label).is_ok());
        let before = seed_body(&mut run);
        let result = reduce_next(
            &mut run,
            &mut store,
            STATE,
            SOURCE,
            BODY,
            DONE,
            Some(OUTPUT),
        );
        check_entry(&run, before, 0, result);
        check_advanced_cursor(&run, &store, source);
        assert!(matches!(run.read_slot(OUTPUT), Ok(SlotValue::I64(8))));
        assert!(matches!(run.read_slot(SOURCE), Ok(value) if *value == accumulator));
        assert!(matches!(run.read_taint(OUTPUT), Ok(value) if value == label));
        assert!(matches!(run.read_taint(STATE), Ok(value) if value == label));
    }

    // The existing CollectStates Kani configuration uses a BTreeMap.
    // Only one collector is addressed here, with no ordering assertions.
    #[kani::proof]
    #[kani::unwind(5)]
    fn collect_next_reentry() {
        // No deadline is set. Exercise every valid start timestamp without a host clock.
        crate::primitives::collect::install_deterministic_time_source_for_test(
            vb_core::time::DeterministicTimeSource::new(kani::any()),
        );
        let mut run = frame();
        let mut store = ValueStore::new();
        let mut states = CollectStates::new();
        let Ok(list) = store.insert_list([
            SlotValue::I64(10),
            SlotValue::I64(20),
            SlotValue::I64(30),
            SlotValue::I64(40),
        ]) else {
            panic!("two pages")
        };
        assert!(run.write_slot(SOURCE, SlotValue::List(list)).is_ok());
        assert!(
            collect_start(
                &mut run,
                &mut store,
                &mut states,
                SOURCE,
                100,
                2,
                BODY,
                DONE,
                Some(STATE),
                None
            )
            .is_ok()
        );
        check_page(&run, &states, &store, 2, [10, 20]);
        let before = seed_body(&mut run);
        let executed = run.executed();
        let result = collect_next(&mut run, &mut store, &mut states, STATE, BODY, DONE);
        check_entry(&run, before, executed, result);
        check_page(&run, &states, &store, 4, [30, 40]);
    }

    fn check_page(
        run: &RunFrame,
        states: &CollectStates,
        store: &ValueStore,
        cursor: usize,
        expected: [i64; 2],
    ) {
        let Ok(SlotValue::List(page)) = run.read_slot(STATE) else {
            panic!("collector did not publish a page")
        };
        let state = states.find(run.run_id(), STATE, *page);
        assert_eq!(state.map(|s| s.cursor), Some(cursor));
        assert!(
            matches!(store.list(*page), Ok([SlotValue::I64(a), SlotValue::I64(b)])
            if [*a, *b] == expected)
        );
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn collect_page_reentry() {
        let mut run = frame();
        let mut store = ValueStore::new();
        let Ok(list) = store.insert_list([SlotValue::I64(10), SlotValue::I64(20)]) else {
            panic!("one page")
        };
        assert!(run.write_slot(STATE, SlotValue::List(list)).is_ok());
        let before = seed_body(&mut run);
        let result = collect_page(
            &mut run,
            &mut store,
            &mut CollectStates::new(),
            STATE,
            BODY,
            DONE,
        );
        check_entry(&run, before, 0, result);
    }

    fn repeat_frame() -> RunFrame {
        let mut run = frame();
        let Ok(packed) = vb_core::engine::repeat::encode_repeat_state(3, 1) else {
            panic!("attempt one of three")
        };
        assert!(run.write_slot(STATE, SlotValue::I64(packed)).is_ok());
        run
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn repeat_attempt_reentry() {
        let mut run = repeat_frame();
        let before = seed_body(&mut run);
        let result = repeat_attempt(&mut run, STATE, BODY, DONE);
        check_entry(&run, before, 0, result);
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn repeat_check_reentry() {
        let mut run = repeat_frame();
        let before = seed_body(&mut run);
        let result = repeat_check(&mut run, STATE, DONE, Some(BODY), StepIdx::ZERO);
        check_entry(&run, before, 0, result);
    }
}
