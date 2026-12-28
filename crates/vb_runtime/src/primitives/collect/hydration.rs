fn core_event_seq(seq: vb_storage::EventSeq) -> EventSeq {
    EventSeq::new(seq.get())
}

pub fn hydrate_collect_states_from_recovered_journal(
    events: &[JournalEvent],
) -> Result<CollectStates, EngineError> {
    let mut states = CollectStates::new();
    states.hydrate_journal_events(events)?;
    Ok(states)
}

fn validate_hydrated_identity(
    state: &CollectPaginationState,
    run_id: RunId,
    collector_slot: SlotIdx,
    event_seq: Option<EventSeq>,
) -> Result<(), EngineError> {
    validate_hydrated_run(state, run_id, collector_slot, event_seq)?;
    validate_hydrated_slot(state, run_id, collector_slot, event_seq)
}

fn validate_hydrated_run(
    state: &CollectPaginationState,
    run_id: RunId,
    collector_slot: SlotIdx,
    event_seq: Option<EventSeq>,
) -> Result<(), EngineError> {
    if !page_identity::same_run(state.run_id.get(), run_id.get()) {
        return Err(EngineError::CollectExtraHydrationFailed {
            kind: CollectExtraHydrationFailureKind::RunMismatch {
                expected: run_id,
                actual: state.run_id,
            },
            run_id,
            collector_slot,
            event_seq,
        });
    }
    Ok(())
}

fn validate_hydrated_slot(
    state: &CollectPaginationState,
    run_id: RunId,
    collector_slot: SlotIdx,
    event_seq: Option<EventSeq>,
) -> Result<(), EngineError> {
    if !page_identity::same_slot(state.collector_slot.get(), collector_slot.get()) {
        return Err(EngineError::CollectExtraHydrationFailed {
            kind: CollectExtraHydrationFailureKind::SlotMismatch {
                expected: collector_slot,
                actual: state.collector_slot,
            },
            run_id,
            collector_slot,
            event_seq,
        });
    }
    Ok(())
}

fn validate_hydrated_page(
    state: &CollectPaginationState,
    run_id: RunId,
    collector_slot: SlotIdx,
    event_seq: Option<EventSeq>,
    expected: ListId,
) -> Result<(), EngineError> {
    if !page_identity::same_page(state.current_page.get(), expected.get()) {
        return Err(EngineError::CollectExtraHydrationFailed {
            kind: CollectExtraHydrationFailureKind::CurrentPageMismatch {
                expected,
                actual: state.current_page,
            },
            run_id,
            collector_slot,
            event_seq,
        });
    }
    Ok(())
}

fn collect_page_from_event_value(
    run_id: RunId,
    collector_slot: SlotIdx,
    event_seq: Option<EventSeq>,
    value: Option<&[u8]>,
) -> Result<Option<ListId>, EngineError> {
    match value {
        Some(bytes) => match postcard::from_bytes::<SlotValue>(bytes) {
            Ok(SlotValue::List(page)) => Ok(Some(page)),
            Ok(_) => Ok(None),
            Err(_) => Err(EngineError::CollectExtraHydrationFailed {
                kind: CollectExtraHydrationFailureKind::DecodeFailed,
                run_id,
                collector_slot,
                event_seq,
            }),
        },
        None => Ok(None),
    }
}
