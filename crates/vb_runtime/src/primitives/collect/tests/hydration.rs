#[test]
fn collect_next_immediate_duplicate_page_with_intervening_allocations_returns_duplicate_and_preserves_state()
-> proptest::test_runner::TestCaseResult {
    let mut scenario = CollectScenario::start(
        vec![SlotValue::I64(11), SlotValue::I64(22), SlotValue::I64(33)],
        3,
        1,
    )?;
    let page1 = scenario
        .current_page()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let unrelated_before_next = scenario
        .store
        .insert_list(Box::from([SlotValue::I64(900)]))
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!(
                "insert unrelated list before next: {e:?}"
            ))
        })?;

    proptest::prop_assert_eq!(
        scenario
            .next()
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        vb_core::EngineSignal::Continue
    );
    let page2 = scenario
        .current_page()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let unrelated_after_next = scenario
        .store
        .insert_list(Box::from([SlotValue::I64(901)]))
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!(
                "insert unrelated list after next: {e:?}"
            ))
        })?;
    let before = scenario
        .states
        .capture_state(scenario.run.run_id(), scenario.collector)
        .ok_or("expected live collect state before duplicate rejection".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;

    scenario
        .write_collector_page(page1)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let result = collect_next(
        &mut scenario.run,
        &mut scenario.store,
        &mut scenario.states,
        scenario.collector,
        scenario.body,
        scenario.done,
    );

    proptest::prop_assert_eq!(
        unrelated_before_next,
        ListId::new(
            page1
                .get()
                .checked_add(1)
                .ok_or("page1 list id overflow".to_owned())
                .map_err(proptest::test_runner::TestCaseError::fail)?
        )
    );
    proptest::prop_assert_eq!(
        page2,
        ListId::new(
            unrelated_before_next
                .get()
                .checked_add(1)
                .ok_or("unrelated list id overflow".to_owned())
                .map_err(proptest::test_runner::TestCaseError::fail)?
        )
    );
    proptest::prop_assert_eq!(
        unrelated_after_next,
        ListId::new(
            page2
                .get()
                .checked_add(1)
                .ok_or("page2 list id overflow".to_owned())
                .map_err(proptest::test_runner::TestCaseError::fail)?
        )
    );
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::CollectPageOrderViolation {
            kind: CollectPageOrderViolationKind::Duplicate,
            run_id: scenario.run.run_id(),
            collector_slot: scenario.collector,
            expected_page: page2,
            observed_page: page1,
        })
    );
    proptest::prop_assert_eq!(
        scenario
            .states
            .capture_state(scenario.run.run_id(), scenario.collector),
        Some(before)
    );
    proptest::prop_assert_eq!(
        slot_list_id(&scenario.run, scenario.collector)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        page1
    );
    assert_slot_list_items(
        &scenario.run,
        &scenario.store,
        SlotIdx::new(0),
        &[SlotValue::I64(11), SlotValue::I64(22), SlotValue::I64(33)],
    )?;
    Ok(())
}

#[test]
fn collect_next_stale_page_returns_order_violation_stale_and_preserves_state()
-> proptest::test_runner::TestCaseResult {
    let mut scenario = CollectScenario::start(
        vec![SlotValue::I64(7), SlotValue::I64(8), SlotValue::I64(9)],
        3,
        1,
    )?;
    let page1 = scenario
        .current_page()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        scenario
            .next()
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        vb_core::EngineSignal::Continue
    );
    proptest::prop_assert_eq!(
        scenario
            .next()
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        vb_core::EngineSignal::Continue
    );
    let page3 = scenario
        .current_page()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let before = scenario
        .states
        .capture_state(scenario.run.run_id(), scenario.collector)
        .ok_or("expected live collect state before stale rejection".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;

    scenario
        .write_collector_page(page1)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let result = collect_next(
        &mut scenario.run,
        &mut scenario.store,
        &mut scenario.states,
        scenario.collector,
        scenario.body,
        scenario.done,
    );

    proptest::prop_assert_eq!(
        result,
        Err(EngineError::CollectPageOrderViolation {
            kind: CollectPageOrderViolationKind::Stale,
            run_id: scenario.run.run_id(),
            collector_slot: scenario.collector,
            expected_page: page3,
            observed_page: page1,
        })
    );
    proptest::prop_assert_eq!(
        scenario
            .states
            .capture_state(scenario.run.run_id(), scenario.collector),
        Some(before)
    );
    Ok(())
}

#[test]
fn collect_next_future_page_returns_order_violation_out_of_order_and_preserves_state()
-> proptest::test_runner::TestCaseResult {
    let mut scenario = CollectScenario::start(
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
        3,
        1,
    )?;
    let expected_page = scenario
        .current_page()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let before = scenario
        .states
        .capture_state(scenario.run.run_id(), scenario.collector)
        .ok_or("expected live collect state before future-page rejection".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let future_page = scenario
        .store
        .insert_list(Box::from([SlotValue::I64(99)]))
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("insert future page: {e:?}"))
        })?;

    scenario
        .write_collector_page(future_page)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let result = collect_next(
        &mut scenario.run,
        &mut scenario.store,
        &mut scenario.states,
        scenario.collector,
        scenario.body,
        scenario.done,
    );

    proptest::prop_assert_eq!(
        result,
        Err(EngineError::CollectPageOrderViolation {
            kind: CollectPageOrderViolationKind::OutOfOrder,
            run_id: scenario.run.run_id(),
            collector_slot: scenario.collector,
            expected_page,
            observed_page: future_page,
        })
    );
    proptest::prop_assert_eq!(
        scenario
            .states
            .capture_state(scenario.run.run_id(), scenario.collector),
        Some(before)
    );
    assert_slot_list_items(
        &scenario.run,
        &scenario.store,
        SlotIdx::new(0),
        &[SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    )?;
    Ok(())
}

#[test]
fn collect_hydration_empty_extra_returns_empty_extra_error_and_no_state() {
    let run_id = RunId::new(3901);
    let collector = SlotIdx::new(1);
    let mut states = CollectStates::new();

    assert_eq!(
        states.hydrate_extra(run_id, collector, &[]),
        Err(EngineError::CollectExtraHydrationFailed {
            kind: CollectExtraHydrationFailureKind::EmptyExtra,
            run_id,
            collector_slot: collector,
            event_seq: None,
        })
    );
    assert_eq!(states.capture_state(run_id, collector), None);
}

#[test]
fn collect_hydration_corrupt_extra_returns_decode_failed_and_no_state() {
    let run_id = RunId::new(3902);
    let collector = SlotIdx::new(1);
    let mut states = CollectStates::new();

    assert_eq!(
        states.hydrate_extra(run_id, collector, &[0xFF, 0x00, 0x13]),
        Err(EngineError::CollectExtraHydrationFailed {
            kind: CollectExtraHydrationFailureKind::DecodeFailed,
            run_id,
            collector_slot: collector,
            event_seq: None,
        })
    );
    assert_eq!(states.capture_state(run_id, collector), None);
}

#[test]
fn recovered_collect_state_rejects_run_mismatch_and_inserts_no_state()
-> proptest::test_runner::TestCaseResult {
    let durable_run = RunId::new(3801);
    let encoded_run = RunId::new(9999);
    let collector = SlotIdx::new(1);
    let state = qi37_3_valid_state(encoded_run, collector, ListId::new(10), ListId::new(20));
    let extra = postcard::to_allocvec(&state)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("encode state: {e:?}")))?;
    let event = JournalEvent::SlotWrittenEvent {
        run: durable_run,
        seq: EventSeq::new(3),
        slot: collector,
        value: None,
        extra: Some(extra),
        attempt: 1,
    };

    proptest::prop_assert_eq!(
        hydrate_collect_states_from_recovered_journal(&[event]),
        Err(EngineError::CollectExtraHydrationFailed {
            kind: CollectExtraHydrationFailureKind::RunMismatch {
                expected: durable_run,
                actual: encoded_run,
            },
            run_id: durable_run,
            collector_slot: collector,
            event_seq: Some(CoreEventSeq::new(3)),
        })
    );
    proptest::prop_assert_eq!(
        CollectStates::new().capture_state(durable_run, collector),
        None
    );
    Ok(())
}

#[test]
fn recovered_collect_state_rejects_slot_mismatch_and_inserts_no_state()
-> proptest::test_runner::TestCaseResult {
    let run_id = RunId::new(3801);
    let event_slot = SlotIdx::new(1);
    let encoded_slot = SlotIdx::new(2);
    let state = qi37_3_valid_state(run_id, encoded_slot, ListId::new(10), ListId::new(20));
    let extra = postcard::to_allocvec(&state)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("encode state: {e:?}")))?;
    let event = JournalEvent::SlotWrittenEvent {
        run: run_id,
        seq: EventSeq::new(4),
        slot: event_slot,
        value: None,
        extra: Some(extra),
        attempt: 1,
    };

    proptest::prop_assert_eq!(
        hydrate_collect_states_from_recovered_journal(&[event]),
        Err(EngineError::CollectExtraHydrationFailed {
            kind: CollectExtraHydrationFailureKind::SlotMismatch {
                expected: event_slot,
                actual: encoded_slot,
            },
            run_id,
            collector_slot: event_slot,
            event_seq: Some(CoreEventSeq::new(4)),
        })
    );
    proptest::prop_assert_eq!(CollectStates::new().capture_state(run_id, event_slot), None);
    Ok(())
}

#[test]
fn collect_hydration_current_page_mismatch_returns_page_mismatch_and_no_state()
-> proptest::test_runner::TestCaseResult {
    let run_id = RunId::new(3802);
    let collector = SlotIdx::new(1);
    let expected_page = ListId::new(21);
    let actual_page = ListId::new(20);
    let state = qi37_3_valid_state(run_id, collector, ListId::new(10), actual_page);
    let extra = postcard::to_allocvec(&state)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("encode state: {e:?}")))?;
    let encoded_value = postcard::to_allocvec(&SlotValue::List(expected_page)).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("encode slot value: {e:?}"))
    })?;
    let event = JournalEvent::SlotWrittenEvent {
        run: run_id,
        seq: EventSeq::new(5),
        slot: collector,
        value: Some(encoded_value),
        extra: Some(extra),
        attempt: 1,
    };
    let mut states = CollectStates::new();

    proptest::prop_assert_eq!(
        states.hydrate_journal_events(&[event]),
        Err(EngineError::CollectExtraHydrationFailed {
            kind: CollectExtraHydrationFailureKind::CurrentPageMismatch {
                expected: expected_page,
                actual: actual_page,
            },
            run_id,
            collector_slot: collector,
            event_seq: Some(CoreEventSeq::new(5)),
        })
    );
    proptest::prop_assert_eq!(states.capture_state(run_id, collector), None);
    Ok(())
}

#[test]
fn collect_hydration_corrupt_slot_value_with_collect_extra_returns_decode_failed_and_no_state()
-> proptest::test_runner::TestCaseResult {
    let run_id = RunId::new(3803);
    let collector = SlotIdx::new(1);
    let state = qi37_3_valid_state(run_id, collector, ListId::new(10), ListId::new(20));
    let extra = postcard::to_allocvec(&state)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("encode state: {e:?}")))?;
    let event = JournalEvent::SlotWrittenEvent {
        run: run_id,
        seq: EventSeq::new(6),
        slot: collector,
        value: Some(vec![0xFF, 0x00, 0x13]),
        extra: Some(extra),
        attempt: 1,
    };
    let mut states = CollectStates::new();

    proptest::prop_assert_eq!(
        states.hydrate_journal_events(&[event]),
        Err(EngineError::CollectExtraHydrationFailed {
            kind: CollectExtraHydrationFailureKind::DecodeFailed,
            run_id,
            collector_slot: collector,
            event_seq: Some(CoreEventSeq::new(6)),
        })
    );
    proptest::prop_assert_eq!(states.capture_state(run_id, collector), None);
    Ok(())
}

#[test]
fn collect_page_returns_continue_signal_on_success() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        collector,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    )?;
    let result = collect_page(&mut run, &mut store, &mut states, collector, body, done);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    Ok(())
}

#[test]
fn collect_page_returns_type_mismatch_when_collector_is_bool()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    run.write_slot(collector, SlotValue::Bool(true))?;
    let result = collect_page(
        &mut run,
        &mut store,
        &mut states,
        collector,
        StepIdx::new(1),
        StepIdx::new(2),
    );
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::TypeMismatch {
            expected: "list",
            found: "boolean"
        })
    );
    Ok(())
}

#[test]
fn collect_page_returns_type_mismatch_when_collector_is_null()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    run.write_slot(collector, SlotValue::Null)?;
    let result = collect_page(
        &mut run,
        &mut store,
        &mut states,
        collector,
        StepIdx::new(1),
        StepIdx::new(2),
    );
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::TypeMismatch {
            expected: "list",
            found: "null"
        })
    );
    Ok(())
}

#[test]
fn collect_page_handles_empty_list_collector() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    list_in_slot(&mut run, &mut store, collector, vec![])?;
    let result = collect_page(&mut run, &mut store, &mut states, collector, body, done);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    Ok(())
}

#[test]
fn collect_page_works_with_collector_slot_at_zero() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let collector = SlotIdx::ZERO;
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    list_in_slot(&mut run, &mut store, collector, vec![SlotValue::I64(42)])?;
    let result = collect_page(&mut run, &mut store, &mut states, collector, body, done);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    Ok(())
}

#[test]
fn collect_page_does_not_panic_with_max_slot_collector() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let collector = SlotIdx::new(7);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    list_in_slot(&mut run, &mut store, collector, vec![SlotValue::I64(99)])?;
    let result = collect_page(&mut run, &mut store, &mut states, collector, body, done);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    Ok(())
}

#[test]
fn collect_page_succeeds_with_heterogeneous_list_items() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        collector,
        vec![
            SlotValue::I64(1),
            SlotValue::Bool(true),
            SlotValue::Null,
            SlotValue::I64(2),
        ],
    )?;
    let result = collect_page(&mut run, &mut store, &mut states, collector, body, done);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    Ok(())
}

#[test]
fn collect_total_items_consumed_survives_completion() -> proptest::test_runner::TestCaseResult {
    let mut scenario = CollectScenario::start(
        vec![
            SlotValue::I64(1),
            SlotValue::I64(2),
            SlotValue::I64(3),
            SlotValue::I64(4),
            SlotValue::I64(5),
        ],
        5,
        2,
    )?;
    proptest::prop_assert_eq!(scenario.states.total_items_consumed(), 2);
    scenario
        .next()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(scenario.states.total_items_consumed(), 4);
    scenario
        .next()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(scenario.states.total_items_consumed(), 5);
    scenario
        .next()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        scenario
            .states
            .capture_state(scenario.run.run_id(), scenario.collector),
        None
    );
    proptest::prop_assert_eq!(scenario.states.total_items_consumed(), 5);
    Ok(())
}

#[test]
fn collect_total_items_consumed_ignores_duplicate_upsert() -> proptest::test_runner::TestCaseResult
{
    let mut scenario = CollectScenario::start(vec![SlotValue::I64(1), SlotValue::I64(2)], 2, 2)?;
    proptest::prop_assert_eq!(scenario.states.total_items_consumed(), 2);
    let page = scenario
        .current_page()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let live = scenario
        .states
        .find(scenario.run.run_id(), scenario.collector, page)
        .ok_or("live state missing for re-upsert".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    scenario.states.upsert(live).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("re-upsert: {error:?}"))
    })?;
    proptest::prop_assert_eq!(scenario.states.total_items_consumed(), 2);
    Ok(())
}

#[test]
fn collect_total_pages_delivered_survives_completion() -> proptest::test_runner::TestCaseResult {
    let mut scenario = CollectScenario::start(
        vec![
            SlotValue::I64(1),
            SlotValue::I64(2),
            SlotValue::I64(3),
            SlotValue::I64(4),
            SlotValue::I64(5),
        ],
        5,
        2,
    )?;
    proptest::prop_assert_eq!(scenario.states.total_pages_delivered(), 1);
    scenario
        .next()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(scenario.states.total_pages_delivered(), 2);
    scenario
        .next()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(scenario.states.total_pages_delivered(), 3);
    scenario
        .next()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        scenario
            .states
            .capture_state(scenario.run.run_id(), scenario.collector),
        None
    );
    proptest::prop_assert_eq!(scenario.states.total_pages_delivered(), 3);
    Ok(())
}

#[test]
fn collect_total_pages_delivered_ignores_duplicate_upsert() -> proptest::test_runner::TestCaseResult
{
    let mut scenario = CollectScenario::start(vec![SlotValue::I64(1), SlotValue::I64(2)], 2, 2)?;
    proptest::prop_assert_eq!(scenario.states.total_pages_delivered(), 1);
    let page = scenario
        .current_page()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let live = scenario
        .states
        .find(scenario.run.run_id(), scenario.collector, page)
        .ok_or("live state missing for re-upsert".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    scenario.states.upsert(live).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("re-upsert: {error:?}"))
    })?;
    proptest::prop_assert_eq!(scenario.states.total_pages_delivered(), 1);
    Ok(())
}

fn collect_page_event(
    run_id: RunId,
    seq: u64,
    collector: SlotIdx,
    page: ListId,
    extra: Vec<u8>,
) -> Result<JournalEvent, String> {
    let value = postcard::to_allocvec(&SlotValue::List(page))
        .map_err(|e| format!("encode slot value: {e:?}"))?;
    Ok(JournalEvent::SlotWrittenEvent {
        run: run_id,
        seq: EventSeq::new(seq),
        slot: collector,
        value: Some(value),
        extra: Some(extra),
        attempt: 1,
    })
}

#[test]
fn collect_hydration_finalization_marker_removes_state_and_keeps_totals()
-> proptest::test_runner::TestCaseResult {
    let run_id = RunId::new(3810);
    let collector = SlotIdx::new(1);
    let output = SlotIdx::new(2);
    let page = ListId::new(20);
    let state = qi37_3_valid_state(run_id, collector, ListId::new(10), page);
    let pagination = postcard::to_allocvec(&state)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("encode state: {e:?}")))?;
    let marker = super::encode_finalization_extra(collector)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("encode marker: {e:?}")))?;
    let mut states = CollectStates::new();

    states
        .hydrate_journal_events(&[collect_page_event(run_id, 1, collector, page, pagination)
            .map_err(proptest::test_runner::TestCaseError::fail)?])
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("hydrate page: {e:?}")))?;
    proptest::prop_assert_eq!(states.capture_state(run_id, collector), Some(state));
    let consumed = states.total_items_consumed();
    let delivered = states.total_pages_delivered();
    proptest::prop_assert!(consumed > 0 && delivered > 0);

    states
        .hydrate_journal_events(&[
            collect_page_event(run_id, 2, output, ListId::new(30), marker)
                .map_err(proptest::test_runner::TestCaseError::fail)?,
        ])
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("hydrate finalization: {e:?}"))
        })?;

    proptest::prop_assert_eq!(states.capture_state(run_id, collector), None);
    proptest::prop_assert_eq!(states.total_items_consumed(), consumed);
    proptest::prop_assert_eq!(states.total_pages_delivered(), delivered);
    Ok(())
}

#[test]
fn collect_hydration_finalization_marker_only_removes_named_collector()
-> proptest::test_runner::TestCaseResult {
    let run_id = RunId::new(3811);
    let kept = SlotIdx::new(1);
    let finalized = SlotIdx::new(3);
    let other_run = RunId::new(3812);
    let page = ListId::new(20);
    let mut states = CollectStates::new();
    for (run, slot) in [(run_id, kept), (run_id, finalized), (other_run, finalized)] {
        let state = qi37_3_valid_state(run, slot, ListId::new(10), page);
        let extra = postcard::to_allocvec(&state).map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("encode state: {e:?}"))
        })?;
        states
            .hydrate_journal_events(&[collect_page_event(run, 1, slot, page, extra)
                .map_err(proptest::test_runner::TestCaseError::fail)?])
            .map_err(|e| {
                proptest::test_runner::TestCaseError::fail(format!("hydrate page: {e:?}"))
            })?;
    }
    let marker = super::encode_finalization_extra(finalized)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("encode marker: {e:?}")))?;

    states
        .hydrate_journal_events(&[collect_page_event(
            run_id,
            2,
            SlotIdx::new(4),
            ListId::new(30),
            marker,
        )
        .map_err(proptest::test_runner::TestCaseError::fail)?])
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("hydrate finalization: {e:?}"))
        })?;

    proptest::prop_assert_eq!(
        states.capture_state(run_id, kept),
        Some(qi37_3_valid_state(run_id, kept, ListId::new(10), page))
    );
    proptest::prop_assert_eq!(states.capture_state(run_id, finalized), None);
    proptest::prop_assert_eq!(
        states.capture_state(other_run, finalized),
        Some(qi37_3_valid_state(
            other_run,
            finalized,
            ListId::new(10),
            page
        ))
    );
    Ok(())
}

#[test]
fn collect_hydration_malformed_finalization_marker_fails_closed_and_keeps_state()
-> proptest::test_runner::TestCaseResult {
    let run_id = RunId::new(3813);
    let collector = SlotIdx::new(1);
    let page = ListId::new(20);
    let state = qi37_3_valid_state(run_id, collector, ListId::new(10), page);
    let pagination = postcard::to_allocvec(&state)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("encode state: {e:?}")))?;
    let valid = super::encode_finalization_extra(collector)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("encode marker: {e:?}")))?;
    let truncated = valid[..5].to_vec();
    let mut trailing = valid.clone();
    trailing.push(0x00);

    for (label, extra) in [("truncated", truncated), ("trailing", trailing)] {
        let mut states = CollectStates::new();
        states
            .hydrate_journal_events(&[collect_page_event(
                run_id,
                1,
                collector,
                page,
                pagination.clone(),
            )
            .map_err(proptest::test_runner::TestCaseError::fail)?])
            .map_err(|e| {
                proptest::test_runner::TestCaseError::fail(format!("hydrate page: {e:?}"))
            })?;

        let result = states.hydrate_journal_events(&[collect_page_event(
            run_id,
            2,
            SlotIdx::new(2),
            ListId::new(30),
            extra,
        )
        .map_err(proptest::test_runner::TestCaseError::fail)?]);

        proptest::prop_assert!(
            matches!(
                result,
                Err(EngineError::CollectExtraHydrationFailed {
                    kind: CollectExtraHydrationFailureKind::DecodeFailed,
                    ..
                })
            ),
            "{label}: {result:?}"
        );
        proptest::prop_assert_eq!(
            states.capture_state(run_id, collector),
            Some(state),
            "{}",
            format_args!("{label}")
        );
    }
    Ok(())
}

#[test]
fn collect_restore_replays_tlc_edges() -> crate::test_assertions::TestResult {
    let rows = include_str!("../../../../tests/fixtures/collect_restore.txt");
    check_assert_eq!(rows.lines().count(), 10);
    let run = RunId::new(3810);
    let slot = SlotIdx::new(1);
    let page = ListId::new(20);
    let seed = qi37_3_valid_state(run, slot, ListId::new(10), page);
    let bytes = postcard::to_allocvec(&seed).map_err(|e| e.to_string())?;
    for row in rows.lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let &[source, op, live, items, pages, verdict] = fields.as_slice() else {
            return Err(row.into());
        };
        let mut states = CollectStates::new();
        let first = match source {
            "Extra" => states.hydrate_extra(run, slot, &bytes),
            "Journal" => states.hydrate_journal_events(&[collect_page_event(
                run,
                1,
                slot,
                page,
                bytes.clone(),
            )?]),
            _ => return Err(row.into()),
        };
        first.map_err(|e| e.to_string())?;
        let result = match op {
            "Restore" => Ok(()),
            "Duplicate" => states.hydrate_journal_events(&[collect_page_event(
                run,
                2,
                slot,
                page,
                bytes.clone(),
            )?]),
            "Empty" => states.hydrate_extra(run, slot, &[]),
            "WrongPage" => states.hydrate_journal_events(&[collect_page_event(
                run,
                2,
                slot,
                ListId::new(21),
                bytes.clone(),
            )?]),
            "Finish" => states.hydrate_journal_events(&[collect_page_event(
                run,
                2,
                SlotIdx::new(2),
                page,
                super::encode_finalization_extra(slot).map_err(|e| e.to_string())?,
            )?]),
            _ => return Err(row.into()),
        };
        let actual = match result {
            Ok(()) => "Ok",
            Err(EngineError::CollectExtraHydrationFailed { .. }) => "Rejected",
            Err(e) => return Err(e.to_string().into()),
        };
        check_assert_eq!(actual, verdict, "{row}");
        check_assert_eq!(
            states.capture_state(run, slot),
            (live == "TRUE").then_some(seed),
            "{row}"
        );
        check_assert_eq!(states.total_items_consumed().to_string(), items, "{row}");
        check_assert_eq!(states.total_pages_delivered().to_string(), pages, "{row}");
    }
    Ok(())
}
