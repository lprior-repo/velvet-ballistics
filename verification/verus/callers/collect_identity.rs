const CALLS: [&str; 3] = ["page_identity::same_run", "page_identity::same_slot", "page_identity::same_page"];

#[path = "crates/vb_runtime/src/primitives/collect/hydration.rs"]
mod hydration {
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

}

#[path = "crates/vb_runtime/src/primitives/collect/states.rs"]
mod states {
impl CollectStates {
    pub fn find(
        &self,
        run_id: RunId,
        collector_slot: SlotIdx,
        current_page: ListId,
    ) -> Option<CollectPaginationState> {
        self.entries
            .get(&(run_id, collector_slot))
            .filter(|s| page_identity::same_page(s.current_page.get(), current_page.get()))
            .copied()
    }

    fn require_current_page(
        &self,
        run_id: RunId,
        collector_slot: SlotIdx,
        observed_page: ListId,
    ) -> Result<CollectPaginationState, EngineError> {
        let Some(state) = self.entries.get(&(run_id, collector_slot)).copied() else {
            return Err(EngineError::InvalidCompiledWorkflow {
                reason: "collect pagination state missing",
            });
        };
        if page_identity::same_page(state.current_page.get(), observed_page.get()) {
            return Ok(state);
        }
        let kind = self.classify_observed_page((run_id, collector_slot), observed_page);
        Err(EngineError::CollectPageOrderViolation {
            kind,
            run_id,
            collector_slot,
            expected_page: state.current_page,
            observed_page,
        })
    }

    fn hydrate_extra_with_context(
        &mut self,
        run_id: RunId,
        collector_slot: SlotIdx,
        event_seq: Option<EventSeq>,
        expected_page: Option<ListId>,
        extra: &[u8],
    ) -> Result<(), EngineError> {
        let state = Self::decode_hydrated_state(run_id, collector_slot, event_seq, extra)?;
        validate_hydrated_identity(&state, run_id, collector_slot, event_seq)?;
        if let Some(expected) = expected_page {
            validate_hydrated_page(&state, run_id, collector_slot, event_seq, expected)?;
        }
        self.upsert(state)
    }

    fn hydrate_journal_event(&mut self, event: &JournalEvent) -> Result<(), EngineError> {
        match event {
            JournalEvent::SlotWrittenEvent {
                run,
                slot,
                seq,
                value,
                extra: Some(extra),
                ..
            } => self.hydrate_slot_written_extra(*run, *slot, *seq, value.as_deref(), extra),
            _ => Ok(()),
        }
    }

    fn hydrate_slot_written_extra(
        &mut self,
        run: RunId,
        slot: SlotIdx,
        seq: vb_storage::EventSeq,
        value: Option<&[u8]>,
        extra: &[u8],
    ) -> Result<(), EngineError> {
        match vb_storage::decode_slot_written_extra(extra) {
            Ok(vb_storage::DecodedSlotWrittenExtra::Envelope(envelope)) => {
                match envelope.frame_extra {
                    Some(frame_extra) => {
                        self.hydrate_frame_extra(run, slot, seq, value, &frame_extra)
                    }
                    None => {
                        // The last page still needs its body. Only the following
                        // terminal CollectNext writes the original source back
                        // without pagination evidence, before CollectFinish.
                        if let Some(state) = self.entries.get(&(run, slot))
                            && state.cursor == state.item_count
                            && let Some(bytes) = value
                            && let Ok((SlotValue::List(list), [])) =
                                postcard::take_from_bytes::<SlotValue>(bytes)
                            && list == state.source
                        {
                            self.remove(run, slot);
                        }
                        Ok(())
                    }
                }
            }
            Ok(vb_storage::DecodedSlotWrittenExtra::LegacyFrameExtra(frame_extra)) => {
                self.hydrate_frame_extra(run, slot, seq, value, frame_extra)
            }
            Err(_) => Err(EngineError::CollectExtraHydrationFailed {
                kind: CollectExtraHydrationFailureKind::DecodeFailed,
                run_id: run,
                collector_slot: slot,
                event_seq: Some(core_event_seq(seq)),
            }),
        }
    }

    fn hydrate_frame_extra(
        &mut self,
        run: RunId,
        slot: SlotIdx,
        seq: vb_storage::EventSeq,
        value: Option<&[u8]>,
        extra: &[u8],
    ) -> Result<(), EngineError> {
        if let Some(finalized) =
            decode_finalization_extra(run, slot, Some(core_event_seq(seq)), extra)
        {
            self.remove(run, finalized?);
            return Ok(());
        }
        match collect_page_from_event_value(run, slot, Some(core_event_seq(seq)), value)? {
            Some(expected_page) => self.hydrate_extra_with_context(
                run,
                slot,
                Some(core_event_seq(seq)),
                Some(expected_page),
                extra,
            ),
            None if value.is_none() => {
                self.hydrate_extra_with_context(run, slot, Some(core_event_seq(seq)), None, extra)
            }
            None => Ok(()),
        }
    }

}
}
