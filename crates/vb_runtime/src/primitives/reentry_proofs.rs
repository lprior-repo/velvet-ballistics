#![forbid(unsafe_code)]

#[cfg(kani)]
pub mod reentry_harnesses {
    use vb_core::frame::{RunFrame, StepState};
    use vb_core::ids::{RunId, SlotIdx, StepIdx};
    use vb_core::value::SlotValue;
    use vb_core::value_store::ValueStore;
    use vb_core::{EngineError, EngineSignal};

    use crate::primitives::body_entry::DeferredOwned;
    use crate::primitives::body_entry::LegacyEntry;
    use crate::primitives::collect::{
        CollectStates, PageWrite, collect_page, copy_page_range, publish_page,
    };
    use crate::primitives::helpers::decode_iterator_state;
    use crate::primitives::iteration::{self, Cursor};
    use crate::primitives::repeat::{repeat_attempt, repeat_check};
    use std::mem::ManuallyDrop;
    use vb_core::{ListId, Taint};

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

    // Cursor tokens and the two actual items fit on the stack. Check the
    // production selection and frame commit without materializing an arena.
    fn iterator(overflow: &'static str) -> (ManuallyDrop<RunFrame>, Cursor) {
        let mut run = frame();
        let list = ListId::new(kani::any());
        let state = [SlotValue::I64(i64::from(list.get())), SlotValue::I64(1)];
        let Ok((source, index)) = decode_iterator_state(&state) else {
            panic!("iterator state")
        };
        assert_eq!(source, list);
        assert_eq!(index, 1);
        let id = ListId::new(kani::any());
        assert!(ManuallyDrop::new(run.write_slot(STATE, SlotValue::List(id))).is_ok());
        (
            ManuallyDrop::new(run),
            Cursor {
                slot: STATE,
                source,
                index,
                taint: Taint::Clean,
                overflow,
            },
        )
    }

    fn advance_item(
        run: &mut RunFrame,
        cursor: Cursor,
        taint: Taint,
    ) -> Result<EngineSignal, EngineError> {
        let items = [SlotValue::I64(7), SlotValue::I64(8)];
        let Some(item) = cursor.item(&items) else {
            panic!("missing second item")
        };
        let state = ListId::new(kani::any());
        let result =
            iteration::publish::<LegacyEntry>(run, cursor, OUTPUT, BODY, item, taint, state);
        assert!(
            matches!(&*ManuallyDrop::new(run.read_slot(STATE)),Ok(SlotValue::List(id)) if *id == state)
        );
        result
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn for_each_next_reentry() {
        let (mut run, cursor) = iterator("for_each cursor overflow");
        let before = seed_body(&mut run);
        let result = advance_item(&mut run, cursor, Taint::Clean);
        check_entry(&run, before, 0, result);
        assert!(matches!(
            &*ManuallyDrop::new(run.read_slot(OUTPUT)),
            Ok(SlotValue::I64(8))
        ));
        assert!(matches!(
            &*ManuallyDrop::new(run.read_taint(OUTPUT)),
            Ok(Taint::Clean)
        ));
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn reduce_next_reentry() {
        let (mut run, cursor) = iterator("reduce cursor overflow");
        let before = seed_body(&mut run);
        let accumulator = SlotValue::I64(kani::any());
        assert!(ManuallyDrop::new(run.write_slot(SOURCE, accumulator)).is_ok());
        let taint = if kani::any() {
            Taint::Secret
        } else {
            Taint::Clean
        };
        let result = advance_item(&mut run, cursor, taint);
        check_entry(&run, before, 0, result);
        assert!(matches!(
            &*ManuallyDrop::new(run.read_slot(OUTPUT)),
            Ok(SlotValue::I64(8))
        ));
        assert!(matches!(&*ManuallyDrop::new(run.read_taint(OUTPUT)),Ok(value) if *value == taint));
        assert!(
            matches!(&*ManuallyDrop::new(run.read_slot(SOURCE)),Ok(value) if **value == accumulator)
        );
    }

    // The allocator supplies an opaque handle. The production publication
    // path owns the slot write, cursor advance, and subsequent body jump.
    #[kani::proof]
    #[kani::unwind(5)]
    fn collect_next_reentry() {
        let mut run = frame();
        let source = [
            SlotValue::I64(10),
            SlotValue::I64(20),
            SlotValue::I64(30),
            SlotValue::I64(40),
        ];
        let list = ListId::new(kani::any());
        assert!(run.write_slot(SOURCE, SlotValue::List(list)).is_ok());
        let Ok(first) = copy_page_range(&source, 0, 2) else {
            panic!("first page")
        };
        let mut cursor = 0;
        let initial = PageWrite {
            slot: STATE,
            id: ListId::new(kani::any()),
            taint: Taint::Clean,
            start: 0,
            len: first.len(),
        };
        assert!(
            publish_page::<DeferredOwned>(&mut run, initial, BODY, |_, next| {
                cursor = next;
                Ok(())
            })
            .is_ok()
        );
        assert_eq!(cursor, 2);
        let before = seed_body(&mut run);
        let executed = run.executed();
        let Ok(second) = copy_page_range(&source, cursor, 2) else {
            panic!("second page")
        };
        let id = ListId::new(kani::any());
        let page = PageWrite {
            slot: STATE,
            id,
            taint: Taint::Clean,
            start: cursor,
            len: second.len(),
        };
        let result = publish_page::<LegacyEntry>(&mut run, page, BODY, |frame, next| {
            assert_eq!(frame.executed(), executed);
            assert!(matches!(frame.read_slot(STATE),Ok(SlotValue::List(actual)) if *actual == id));
            cursor = next;
            Ok(())
        });
        assert_eq!(cursor, 4);
        check_entry(&run, before, executed, result);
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
