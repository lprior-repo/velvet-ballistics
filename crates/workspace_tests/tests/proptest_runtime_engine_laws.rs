#![forbid(unsafe_code)]

//! Property-test suite for Velvet Ballistics runtime engine laws:
//!
//! 1. `RunFrame` `StepState` transition sequences match
//!    `is_valid_step_state_transition` 1:1, preserve step isolation and
//!    reject-without-mutation semantics, and keep terminal states
//!    (`Cancelled`, `Failed`, `Skipped`) strictly absorbing.
//! 2. `ValueStore` arbitrary symbol/blob/list/object insertion sequences
//!    preserve exact lookup roundtrips (including per-item/per-field taint
//!    and first-key-wins object indexing) and never corrupt previously
//!    inserted handles—including under arena budget caps.
//! 3. `SlotCell` and `RunFrame` arbitrary write/read/taint sequences
//!    maintain the invariant that uninitialized slots never carry detached
//!    taint, and `join_taint` obeys join-semilattice laws and strict
//!    monotonicity.

use bytes::Bytes;
use proptest::prelude::*;
use vb_core::errors::CoreError;
use vb_core::frame::{RunFrame, StepState, is_valid_step_state_transition};
use vb_core::ids::{BlobId, ListId, ObjectId, RunId, SlotIdx, StepIdx, SymbolId};
use vb_core::value::{FiniteF64, SlotCell, SlotValue, Taint, join_taint};
use vb_core::value_store::{ObjectField, ValueStore};

// =============================================================================
// Shared strategies & helpers
// =============================================================================

fn arb_step_state() -> impl Strategy<Value = StepState> {
    prop_oneof![
        Just(StepState::Pending),
        Just(StepState::Running),
        Just(StepState::Succeeded),
        Just(StepState::Failed),
        Just(StepState::Skipped),
        Just(StepState::Waiting),
        Just(StepState::Asking),
        Just(StepState::Cancelled),
    ]
}

fn arb_terminal_step_state() -> impl Strategy<Value = StepState> {
    prop_oneof![
        Just(StepState::Cancelled),
        Just(StepState::Failed),
        Just(StepState::Skipped),
    ]
}

fn is_absorbing_terminal(state: StepState) -> bool {
    matches!(
        state,
        StepState::Cancelled | StepState::Failed | StepState::Skipped
    )
}

fn apply_step_state(
    frame: &mut RunFrame,
    step: StepIdx,
    target: StepState,
) -> Result<(), CoreError> {
    match target {
        StepState::Pending => frame.mark_pending(step),
        StepState::Running => frame.mark_running(step),
        StepState::Succeeded => frame.mark_succeeded(step),
        StepState::Failed => frame.mark_failed(step),
        StepState::Skipped => frame.mark_skipped(step),
        StepState::Waiting => frame.mark_waiting(step),
        StepState::Asking => frame.mark_asking(step),
        StepState::Cancelled => frame.mark_cancelled(step),
        _ => Err(CoreError::InternalInvariantViolation {
            reason: "unknown_step_state".into(),
        }),
    }
}

fn arb_taint() -> impl Strategy<Value = Taint> {
    prop_oneof![
        Just(Taint::Clean),
        Just(Taint::DerivedFromSecret),
        Just(Taint::Secret),
        Just(Taint::Random),
        Just(Taint::TimeDependent),
    ]
}

fn taint_rank(taint: Taint) -> u8 {
    match taint {
        Taint::Clean => 0,
        Taint::DerivedFromSecret => 1,
        Taint::Secret => 2,
        Taint::Random => 3,
        Taint::TimeDependent => 4,
        _ => 5,
    }
}

fn arb_scalar_slot_value() -> impl Strategy<Value = SlotValue> {
    prop_oneof![
        Just(SlotValue::Null),
        any::<bool>().prop_map(SlotValue::Bool),
        any::<i64>().prop_map(SlotValue::I64),
        any::<i64>().prop_map(|v| SlotValue::F64(FiniteF64::from_i64(v))),
    ]
}

fn bounded_index(raw: u16, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    usize::from(raw).checked_rem(len).unwrap_or(0)
}

fn bounded_u16(raw: u16, bound: u16) -> u16 {
    if bound == 0 {
        return 0;
    }
    raw.checked_rem(bound).unwrap_or(0)
}

// =============================================================================
// 1. RunFrame StepState transition & absorbing terminal state laws
// =============================================================================

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Arbitrary `RunFrame` `StepState` transition sequences match
    /// `is_valid_step_state_transition` 1:1, isolate steps from one another,
    /// leave state unchanged on rejected transitions, and keep terminal states
    /// (`Cancelled`, `Failed`, `Skipped`) strictly absorbing.
    #[test]
    fn run_frame_step_state_transitions_match_predicate_and_terminals_absorb(
        step_count in 1u16..=16,
        slot_count in 0u16..=8,
        first_step_raw in any::<u16>(),
        ops in proptest::collection::vec((any::<u16>(), arb_step_state()), 1..=64),
    ) {
        let first_step = StepIdx::new(bounded_u16(first_step_raw, step_count));
        let Ok(mut frame) = RunFrame::new(RunId::new(1), first_step, step_count, slot_count) else {
            return Err(TestCaseError::fail("RunFrame::new failed for valid dimensions"));
        };

        let mut expected_states = vec![StepState::Pending; usize::from(step_count)];
        prop_assert_eq!(&frame.states_snapshot(), &expected_states);

        for (raw_step, target) in ops {
            let step_u16 = bounded_u16(raw_step, step_count);
            let step_idx = StepIdx::new(step_u16);
            let step_pos = usize::from(step_u16);

            let Ok(before) = frame.step_state(step_idx) else {
                return Err(TestCaseError::fail("in-bounds step_state read failed"));
            };
            prop_assert_eq!(expected_states.get(step_pos).copied(), Some(before));

            let predicate_allows = is_valid_step_state_transition(before, target);
            let transition_res = apply_step_state(&mut frame, step_idx, target);

            prop_assert_eq!(
                transition_res.is_ok(),
                predicate_allows,
                "transition {:?} -> {:?} disagreed with is_valid_step_state_transition",
                before,
                target
            );

            let Ok(after) = frame.step_state(step_idx) else {
                return Err(TestCaseError::fail("in-bounds step_state read after transition failed"));
            };

            if predicate_allows {
                prop_assert_eq!(after, target);
                if let Some(slot_ref) = expected_states.get_mut(step_pos) {
                    *slot_ref = target;
                } else {
                    return Err(TestCaseError::fail("shadow state index out of bounds"));
                }
            } else {
                prop_assert!(transition_res.is_err());
                prop_assert_eq!(after, before);
            }

            if is_absorbing_terminal(before) {
                prop_assert_eq!(after, before);
                if target == before {
                    prop_assert!(transition_res.is_ok());
                } else {
                    prop_assert!(transition_res.is_err());
                }
            }

            // Transition on `step_idx` must never alter any other step's state.
            prop_assert_eq!(&frame.states_snapshot(), &expected_states);
        }

        // Out-of-bounds step indices must be rejected without mutating any state.
        let oob_step = StepIdx::new(step_count);
        let snapshot_before = frame.states_snapshot();
        prop_assert_eq!(
            frame.step_state(oob_step),
            Err(CoreError::StepStateOutOfBounds { step: oob_step })
        );
        prop_assert_eq!(
            frame.mark_running(oob_step),
            Err(CoreError::StepStateOutOfBounds { step: oob_step })
        );
        prop_assert_eq!(frame.states_snapshot(), snapshot_before);
    }

    /// Once a step reaches any terminal state (`Cancelled`, `Failed`, `Skipped`)
    /// — either directly from `Pending` or via `Pending -> Running -> terminal` —
    /// any arbitrary suffix of transitions cannot escape it, while self-transitions
    /// remain idempotent.
    #[test]
    fn run_frame_terminal_states_are_strictly_absorbing(
        via_running in any::<bool>(),
        terminal in arb_terminal_step_state(),
        suffix in proptest::collection::vec(arb_step_state(), 1..=32),
    ) {
        let Ok(mut frame) = RunFrame::new(RunId::new(7), StepIdx::ZERO, 2, 1) else {
            return Err(TestCaseError::fail("RunFrame::new failed"));
        };

        if via_running {
            let Ok(()) = frame.mark_running(StepIdx::ZERO) else {
                return Err(TestCaseError::fail("Pending -> Running must succeed"));
            };
        }

        let Ok(()) = apply_step_state(&mut frame, StepIdx::ZERO, terminal) else {
            return Err(TestCaseError::fail("entry into terminal state must succeed"));
        };
        prop_assert_eq!(frame.step_state(StepIdx::ZERO), Ok(terminal));

        for target in suffix {
            let res = apply_step_state(&mut frame, StepIdx::ZERO, target);
            prop_assert_eq!(res.is_ok(), is_valid_step_state_transition(terminal, target));
            if target == terminal {
                prop_assert!(res.is_ok());
            } else {
                prop_assert!(res.is_err());
            }
            prop_assert_eq!(frame.step_state(StepIdx::ZERO), Ok(terminal));
            // Sibling step remains untouched.
            prop_assert_eq!(frame.step_state(StepIdx::new(1)), Ok(StepState::Pending));
        }
    }
}

// =============================================================================
// 2. ValueStore arbitrary insertion roundtrip & handle non-corruption laws
// =============================================================================

#[derive(Debug, Clone)]
enum ValueSpec {
    Scalar(SlotValue),
    SymbolRef(u16),
    BlobRef(u16),
    ListRef(u16),
    ObjectRef(u16),
}

#[derive(Debug, Clone)]
enum StoreOp {
    InsertSymbol(String),
    InsertBlob(Vec<u8>),
    InsertList(Vec<ValueSpec>),
    InsertListWithTaint(Vec<(ValueSpec, Taint)>),
    InsertObject(Vec<(u16, ValueSpec, Taint)>),
}

fn arb_symbol_string() -> impl Strategy<Value = String> {
    proptest::collection::vec(any::<char>(), 0..=24).prop_map(|chars| chars.into_iter().collect())
}

fn arb_value_spec() -> impl Strategy<Value = ValueSpec> {
    prop_oneof![
        4 => arb_scalar_slot_value().prop_map(ValueSpec::Scalar),
        1 => any::<u16>().prop_map(ValueSpec::SymbolRef),
        1 => any::<u16>().prop_map(ValueSpec::BlobRef),
        1 => any::<u16>().prop_map(ValueSpec::ListRef),
        1 => any::<u16>().prop_map(ValueSpec::ObjectRef),
    ]
}

fn arb_store_op() -> impl Strategy<Value = StoreOp> {
    prop_oneof![
        arb_symbol_string().prop_map(StoreOp::InsertSymbol),
        proptest::collection::vec(any::<u8>(), 0..=48).prop_map(StoreOp::InsertBlob),
        proptest::collection::vec(arb_value_spec(), 0..=8).prop_map(StoreOp::InsertList),
        proptest::collection::vec((arb_value_spec(), arb_taint()), 0..=8)
            .prop_map(StoreOp::InsertListWithTaint),
        proptest::collection::vec((any::<u16>(), arb_value_spec(), arb_taint()), 0..=8)
            .prop_map(StoreOp::InsertObject),
    ]
}

struct ExpectedStoreModel {
    symbols: Vec<(SymbolId, String)>,
    blobs: Vec<(BlobId, Vec<u8>)>,
    lists: Vec<(ListId, Vec<(SlotValue, Taint)>)>,
    objects: Vec<(ObjectId, Vec<ObjectField>)>,
}

impl ExpectedStoreModel {
    fn new() -> Self {
        Self {
            symbols: Vec::new(),
            blobs: Vec::new(),
            lists: Vec::new(),
            objects: Vec::new(),
        }
    }

    fn resolve_spec(&self, spec: &ValueSpec) -> SlotValue {
        match spec {
            ValueSpec::Scalar(val) => *val,
            ValueSpec::SymbolRef(idx) => self
                .symbols
                .get(bounded_index(*idx, self.symbols.len()))
                .map_or(SlotValue::Null, |(id, _)| SlotValue::Symbol(*id)),
            ValueSpec::BlobRef(idx) => self
                .blobs
                .get(bounded_index(*idx, self.blobs.len()))
                .map_or(SlotValue::Null, |(id, _)| SlotValue::Blob(*id)),
            ValueSpec::ListRef(idx) => self
                .lists
                .get(bounded_index(*idx, self.lists.len()))
                .map_or(SlotValue::Null, |(id, _)| SlotValue::List(*id)),
            ValueSpec::ObjectRef(idx) => self
                .objects
                .get(bounded_index(*idx, self.objects.len()))
                .map_or(SlotValue::Null, |(id, _)| SlotValue::Object(*id)),
        }
    }

    fn verify_all(&self, store: &ValueStore) -> Result<(), TestCaseError> {
        prop_assert_eq!(store.symbol_count(), self.symbols.len());
        prop_assert_eq!(store.blob_count(), self.blobs.len());
        prop_assert_eq!(store.list_count(), self.lists.len());
        prop_assert_eq!(store.object_count(), self.objects.len());

        let expected_total = u64::try_from(self.symbols.len())
            .unwrap_or(u64::MAX)
            .saturating_add(u64::try_from(self.blobs.len()).unwrap_or(u64::MAX))
            .saturating_add(u64::try_from(self.lists.len()).unwrap_or(u64::MAX))
            .saturating_add(u64::try_from(self.objects.len()).unwrap_or(u64::MAX));
        prop_assert_eq!(store.total_arena_count(), expected_total);

        for (id, expected_str) in &self.symbols {
            prop_assert_eq!(store.symbol(*id), Ok(expected_str.as_str()));
        }

        for (id, expected_bytes) in &self.blobs {
            prop_assert_eq!(store.blob(*id), Ok(expected_bytes.as_slice()));
        }

        for (id, expected_entries) in &self.lists {
            let expected_values: Vec<SlotValue> =
                expected_entries.iter().map(|(val, _)| *val).collect();
            prop_assert_eq!(store.list(*id), Ok(expected_values.as_slice()));

            let Ok(iter) = store.list_items_with_taint(*id) else {
                return Err(TestCaseError::fail(
                    "list_items_with_taint failed for valid ListId",
                ));
            };
            let observed_entries: Vec<(SlotValue, Taint)> = iter.collect();
            prop_assert_eq!(&observed_entries, expected_entries);

            for (pos, (expected_val, expected_taint)) in expected_entries.iter().enumerate() {
                let Ok(idx_u32) = u32::try_from(pos) else {
                    return Err(TestCaseError::fail("list index exceeded u32"));
                };
                prop_assert_eq!(store.list_item(*id, idx_u32), Ok(*expected_val));
                prop_assert_eq!(
                    store.list_item_with_taint(*id, idx_u32),
                    Ok((*expected_val, *expected_taint))
                );
            }
        }

        for (id, expected_fields) in &self.objects {
            prop_assert_eq!(store.object(*id), Ok(expected_fields.as_slice()));

            // Secondary index uses first-key-wins semantics for duplicate keys.
            let mut first_seen: Vec<(SymbolId, SlotValue, Taint)> = Vec::new();
            for field in expected_fields {
                if !first_seen.iter().any(|(k, _, _)| *k == field.key) {
                    first_seen.push((field.key, field.value, field.taint));
                }
            }
            for (key, expected_val, expected_taint) in first_seen {
                prop_assert_eq!(store.object_field(*id, key), Ok(expected_val));
                prop_assert_eq!(
                    store.object_field_with_taint(*id, key),
                    Ok((expected_val, expected_taint))
                );
            }
        }

        Ok(())
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Arbitrary symbol/blob/list/object insertion sequences preserve exact
    /// lookup roundtrips and never corrupt any previously inserted handle.
    #[test]
    fn value_store_arbitrary_insertions_roundtrip_without_corrupting_prior_handles(
        ops in proptest::collection::vec(arb_store_op(), 1..=32),
    ) {
        let mut store = ValueStore::new();
        let mut model = ExpectedStoreModel::new();

        for op in ops {
            match op {
                StoreOp::InsertSymbol(text) => {
                    let Ok(id) = store.insert_symbol(text.clone()) else {
                        return Err(TestCaseError::fail("insert_symbol failed on uncapped store"));
                    };
                    prop_assert_eq!(store.symbol(id), Ok(text.as_str()));
                    model.symbols.push((id, text));
                }
                StoreOp::InsertBlob(bytes_vec) => {
                    let Ok(id) = store.insert_blob(Bytes::from(bytes_vec.clone())) else {
                        return Err(TestCaseError::fail("insert_blob failed on uncapped store"));
                    };
                    prop_assert_eq!(store.blob(id), Ok(bytes_vec.as_slice()));
                    model.blobs.push((id, bytes_vec));
                }
                StoreOp::InsertList(specs) => {
                    let values: Vec<SlotValue> =
                        specs.iter().map(|spec| model.resolve_spec(spec)).collect();
                    let entries: Vec<(SlotValue, Taint)> =
                        values.iter().copied().map(|v| (v, Taint::Clean)).collect();
                    let Ok(id) = store.insert_list(values) else {
                        return Err(TestCaseError::fail("insert_list failed on uncapped store"));
                    };
                    model.lists.push((id, entries));
                }
                StoreOp::InsertListWithTaint(specs) => {
                    let mut values = Vec::with_capacity(specs.len());
                    let mut taints = Vec::with_capacity(specs.len());
                    let mut entries = Vec::with_capacity(specs.len());
                    for (spec, taint) in specs {
                        let val = model.resolve_spec(&spec);
                        values.push(val);
                        taints.push(taint);
                        entries.push((val, taint));
                    }
                    let Ok(id) = store.insert_list_with_taint(
                        values.into_boxed_slice(),
                        taints.into_boxed_slice(),
                    ) else {
                        return Err(TestCaseError::fail("insert_list_with_taint failed on uncapped store"));
                    };
                    model.lists.push((id, entries));
                }
                StoreOp::InsertObject(field_specs) => {
                    if !field_specs.is_empty() && model.symbols.is_empty() {
                        let seed_key = "auto_key".to_owned();
                        let Ok(sym_id) = store.insert_symbol(seed_key.clone()) else {
                            return Err(TestCaseError::fail("seed insert_symbol failed"));
                        };
                        model.symbols.push((sym_id, seed_key));
                    }

                    let mut fields = Vec::with_capacity(field_specs.len());
                    for (key_raw, val_spec, taint) in field_specs {
                        let Some((key_id, _)) = model
                            .symbols
                            .get(bounded_index(key_raw, model.symbols.len()))
                            .cloned()
                        else {
                            return Err(TestCaseError::fail("expected at least one symbol for object key"));
                        };
                        let val = model.resolve_spec(&val_spec);
                        fields.push(ObjectField::with_taint(key_id, val, taint));
                    }
                    let Ok(id) = store.insert_object(fields.clone()) else {
                        return Err(TestCaseError::fail("insert_object failed on uncapped store"));
                    };
                    model.objects.push((id, fields));
                }
            }

            model.verify_all(&store)?;
        }
    }

    /// A capped `ValueStore` enforces `BudgetExceeded { budget: "max_slots", limit }`
    /// once `total_arena_count() == cap` and never corrupts previously inserted handles.
    #[test]
    fn value_store_capped_arena_rejects_overflow_without_corrupting_prior_handles(
        cap in 1u16..=12,
        extra_ops in 1usize..=8,
        payloads in proptest::collection::vec(
            prop_oneof![
                arb_symbol_string().prop_map(StoreOp::InsertSymbol),
                proptest::collection::vec(any::<u8>(), 0..=32).prop_map(StoreOp::InsertBlob),
                proptest::collection::vec(arb_value_spec(), 0..=4).prop_map(StoreOp::InsertList),
            ],
            20..=24,
        ),
    ) {
        let mut store = ValueStore::with_max_slots(cap);
        let mut model = ExpectedStoreModel::new();
        let cap_u64 = u64::from(cap);
        let limit_ops = usize::from(cap).saturating_add(extra_ops);

        for op in payloads.into_iter().take(limit_ops) {
            let at_cap = store.total_arena_count() >= cap_u64;
            match op {
                StoreOp::InsertSymbol(text) => {
                    let res = store.insert_symbol(text.clone());
                    if at_cap {
                        prop_assert_eq!(
                            res,
                            Err(CoreError::BudgetExceeded {
                                budget: "max_slots",
                                limit: cap_u64,
                            })
                        );
                    } else {
                        let Ok(id) = res else {
                            return Err(TestCaseError::fail("insert_symbol under cap failed"));
                        };
                        model.symbols.push((id, text));
                    }
                }
                StoreOp::InsertBlob(bytes_vec) => {
                    let res = store.insert_blob(Bytes::from(bytes_vec.clone()));
                    if at_cap {
                        prop_assert_eq!(
                            res,
                            Err(CoreError::BudgetExceeded {
                                budget: "max_slots",
                                limit: cap_u64,
                            })
                        );
                    } else {
                        let Ok(id) = res else {
                            return Err(TestCaseError::fail("insert_blob under cap failed"));
                        };
                        model.blobs.push((id, bytes_vec));
                    }
                }
                StoreOp::InsertList(specs) => {
                    let values: Vec<SlotValue> =
                        specs.iter().map(|spec| model.resolve_spec(spec)).collect();
                    let entries: Vec<(SlotValue, Taint)> =
                        values.iter().copied().map(|v| (v, Taint::Clean)).collect();
                    let res = store.insert_list(values);
                    if at_cap {
                        prop_assert_eq!(
                            res,
                            Err(CoreError::BudgetExceeded {
                                budget: "max_slots",
                                limit: cap_u64,
                            })
                        );
                    } else {
                        let Ok(id) = res else {
                            return Err(TestCaseError::fail("insert_list under cap failed"));
                        };
                        model.lists.push((id, entries));
                    }
                }
                StoreOp::InsertListWithTaint(_) | StoreOp::InsertObject(_) => {}
            }

            model.verify_all(&store)?;
        }
    }
}

// =============================================================================
// 3. SlotCell & RunFrame detached-taint prevention and join_taint monotonicity
// =============================================================================

#[derive(Debug, Clone)]
enum SlotOp {
    ReadSlot(u16),
    ReadTaint(u16),
    WriteTaint {
        slot: u16,
        taint: Taint,
    },
    WriteSlotClean {
        slot: u16,
        value: SlotValue,
    },
    WriteSlotWithTaint {
        slot: u16,
        value: SlotValue,
        taint: Taint,
    },
    WriteJoinedTaint {
        slot: u16,
        value: SlotValue,
        incoming: Taint,
    },
    Reinitialize(u64),
}

fn arb_slot_op() -> impl Strategy<Value = SlotOp> {
    prop_oneof![
        3 => any::<u16>().prop_map(SlotOp::ReadSlot),
        3 => any::<u16>().prop_map(SlotOp::ReadTaint),
        4 => (any::<u16>(), arb_taint()).prop_map(|(slot, taint)| SlotOp::WriteTaint { slot, taint }),
        3 => (any::<u16>(), arb_scalar_slot_value())
            .prop_map(|(slot, value)| SlotOp::WriteSlotClean { slot, value }),
        4 => (any::<u16>(), arb_scalar_slot_value(), arb_taint())
            .prop_map(|(slot, value, taint)| SlotOp::WriteSlotWithTaint { slot, value, taint }),
        4 => (any::<u16>(), arb_scalar_slot_value(), arb_taint())
            .prop_map(|(slot, value, incoming)| SlotOp::WriteJoinedTaint {
                slot,
                value,
                incoming,
            }),
        1 => any::<u64>().prop_map(SlotOp::Reinitialize),
    ]
}

fn verify_frame_matches_cells(frame: &RunFrame, cells: &[SlotCell]) -> Result<(), TestCaseError> {
    let mut expected_written: u64 = 0;
    let mut expected_slots_snap: Vec<Option<SlotValue>> = Vec::with_capacity(cells.len());
    let mut expected_taints_snap: Vec<Taint> = Vec::with_capacity(cells.len());
    let mut expected_initialized: Vec<(SlotIdx, SlotValue, Taint)> = Vec::new();

    for (idx, cell) in cells.iter().enumerate() {
        let Ok(slot_u16) = u16::try_from(idx) else {
            return Err(TestCaseError::fail("slot index overflowed u16"));
        };
        let slot = SlotIdx::new(slot_u16);

        match cell {
            SlotCell::Empty => {
                prop_assert!(!cell.is_initialized());
                prop_assert!(cell.value_ref().is_none());
                prop_assert!(cell.taint().is_none());
                prop_assert_eq!(
                    frame.read_slot(slot),
                    Err(CoreError::SlotUninitialized { slot })
                );
                prop_assert_eq!(
                    frame.read_taint(slot),
                    Err(CoreError::SlotUninitialized { slot })
                );
                expected_slots_snap.push(None);
                expected_taints_snap.push(Taint::Clean);
            }
            SlotCell::Value { value, taint } => {
                prop_assert!(cell.is_initialized());
                prop_assert_eq!(cell.value_ref(), Some(value));
                prop_assert_eq!(cell.taint(), Some(*taint));
                prop_assert_eq!(frame.read_slot(slot), Ok(value));
                prop_assert_eq!(frame.read_taint(slot), Ok(*taint));
                expected_written = expected_written.saturating_add(1);
                expected_slots_snap.push(Some(*value));
                expected_taints_snap.push(*taint);
                expected_initialized.push((slot, *value, *taint));
            }
        }
    }

    prop_assert_eq!(frame.written_slot_count(), expected_written);
    prop_assert_eq!(frame.slots_snapshot(), expected_slots_snap);
    prop_assert_eq!(frame.taint_snapshot(), expected_taints_snap);
    prop_assert_eq!(frame.initialized_slots(), Ok(expected_initialized));
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Arbitrary write/read/taint/reinitialize sequences on `SlotCell` + `RunFrame`
    /// guarantee that uninitialized slots never carry detached taint, out-of-bounds
    /// operations fail cleanly without side effects, and monotonic taint joins
    /// never decrease taint rank.
    #[test]
    fn slot_cell_and_frame_never_carry_detached_taint(
        slot_count in 1u16..=12,
        ops in proptest::collection::vec(arb_slot_op(), 1..=64),
    ) {
        let Ok(mut frame) = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, slot_count) else {
            return Err(TestCaseError::fail("RunFrame::new failed"));
        };
        let mut cells = vec![SlotCell::empty(); usize::from(slot_count)];
        verify_frame_matches_cells(&frame, &cells)?;

        for op in ops {
            match op {
                SlotOp::ReadSlot(raw) => {
                    let pos = bounded_index(raw, cells.len());
                    let Ok(slot_u16) = u16::try_from(pos) else {
                        return Err(TestCaseError::fail("slot index overflow"));
                    };
                    let slot = SlotIdx::new(slot_u16);
                    let Some(cell) = cells.get(pos) else {
                        return Err(TestCaseError::fail("cell index out of bounds"));
                    };
                    match cell.value_ref() {
                        Some(val) => prop_assert_eq!(frame.read_slot(slot), Ok(val)),
                        None => prop_assert_eq!(
                            frame.read_slot(slot),
                            Err(CoreError::SlotUninitialized { slot })
                        ),
                    }
                }
                SlotOp::ReadTaint(raw) => {
                    let pos = bounded_index(raw, cells.len());
                    let Ok(slot_u16) = u16::try_from(pos) else {
                        return Err(TestCaseError::fail("slot index overflow"));
                    };
                    let slot = SlotIdx::new(slot_u16);
                    let Some(cell) = cells.get(pos) else {
                        return Err(TestCaseError::fail("cell index out of bounds"));
                    };
                    match cell.taint() {
                        Some(taint) => prop_assert_eq!(frame.read_taint(slot), Ok(taint)),
                        None => prop_assert_eq!(
                            frame.read_taint(slot),
                            Err(CoreError::SlotUninitialized { slot })
                        ),
                    }
                }
                SlotOp::WriteTaint { slot: raw, taint } => {
                    let pos = bounded_index(raw, cells.len());
                    let Ok(slot_u16) = u16::try_from(pos) else {
                        return Err(TestCaseError::fail("slot index overflow"));
                    };
                    let slot = SlotIdx::new(slot_u16);
                    let Some(cell) = cells.get_mut(pos) else {
                        return Err(TestCaseError::fail("cell index out of bounds"));
                    };
                    let res = frame.write_taint(slot, taint);
                    match cell {
                        SlotCell::Empty => {
                            // Uninitialized slots must reject detached taint writes.
                            prop_assert_eq!(res, Err(CoreError::SlotUninitialized { slot }));
                            prop_assert_eq!(
                                frame.read_taint(slot),
                                Err(CoreError::SlotUninitialized { slot })
                            );
                        }
                        SlotCell::Value { value, .. } => {
                            prop_assert_eq!(res, Ok(()));
                            *cell = SlotCell::value(*value, taint);
                        }
                    }
                }
                SlotOp::WriteSlotClean { slot: raw, value } => {
                    let pos = bounded_index(raw, cells.len());
                    let Ok(slot_u16) = u16::try_from(pos) else {
                        return Err(TestCaseError::fail("slot index overflow"));
                    };
                    let slot = SlotIdx::new(slot_u16);
                    prop_assert_eq!(frame.write_slot(slot, value), Ok(()));
                    if let Some(cell) = cells.get_mut(pos) {
                        *cell = SlotCell::value(value, Taint::Clean);
                    } else {
                        return Err(TestCaseError::fail("cell index out of bounds"));
                    }
                }
                SlotOp::WriteSlotWithTaint {
                    slot: raw,
                    value,
                    taint,
                } => {
                    let pos = bounded_index(raw, cells.len());
                    let Ok(slot_u16) = u16::try_from(pos) else {
                        return Err(TestCaseError::fail("slot index overflow"));
                    };
                    let slot = SlotIdx::new(slot_u16);
                    prop_assert_eq!(frame.write_slot_with_taint(slot, value, taint), Ok(()));
                    if let Some(cell) = cells.get_mut(pos) {
                        *cell = SlotCell::value(value, taint);
                    } else {
                        return Err(TestCaseError::fail("cell index out of bounds"));
                    }
                }
                SlotOp::WriteJoinedTaint {
                    slot: raw,
                    value,
                    incoming,
                } => {
                    let pos = bounded_index(raw, cells.len());
                    let Ok(slot_u16) = u16::try_from(pos) else {
                        return Err(TestCaseError::fail("slot index overflow"));
                    };
                    let slot = SlotIdx::new(slot_u16);
                    let prior_taint = cells
                        .get(pos)
                        .and_then(SlotCell::taint)
                        .unwrap_or(Taint::Clean);
                    let joined = join_taint(prior_taint, incoming);
                    prop_assert!(taint_rank(joined) >= taint_rank(prior_taint));
                    prop_assert!(taint_rank(joined) >= taint_rank(incoming));
                    prop_assert_eq!(frame.write_slot_with_taint(slot, value, joined), Ok(()));
                    if let Some(cell) = cells.get_mut(pos) {
                        *cell = SlotCell::value(value, joined);
                    } else {
                        return Err(TestCaseError::fail("cell index out of bounds"));
                    }
                }
                SlotOp::Reinitialize(run_id_raw) => {
                    prop_assert_eq!(
                        frame.reinitialize(RunId::new(run_id_raw), StepIdx::ZERO, 1, slot_count),
                        Ok(())
                    );
                    for cell in &mut cells {
                        *cell = SlotCell::empty();
                    }
                }
            }

            verify_frame_matches_cells(&frame, &cells)?;
        }

        // Out-of-bounds slot accesses must always return SlotOutOfBounds without side effects.
        let oob_slot = SlotIdx::new(slot_count);
        prop_assert_eq!(
            frame.read_slot(oob_slot),
            Err(CoreError::SlotOutOfBounds { slot: oob_slot })
        );
        prop_assert_eq!(
            frame.read_taint(oob_slot),
            Err(CoreError::SlotOutOfBounds { slot: oob_slot })
        );
        prop_assert_eq!(
            frame.write_slot(oob_slot, SlotValue::Null),
            Err(CoreError::SlotOutOfBounds { slot: oob_slot })
        );
        prop_assert_eq!(
            frame.write_slot_with_taint(oob_slot, SlotValue::Null, Taint::Secret),
            Err(CoreError::SlotOutOfBounds { slot: oob_slot })
        );
        prop_assert_eq!(
            frame.write_taint(oob_slot, Taint::Secret),
            Err(CoreError::SlotOutOfBounds { slot: oob_slot })
        );
        verify_frame_matches_cells(&frame, &cells)?;
    }

    /// `join_taint` forms a bounded join-semilattice with bottom `Taint::Clean`
    /// and top `Taint::TimeDependent`, and repeated joins across arbitrary taint
    /// sequences are strictly monotonic (never regressing and never silently
    /// downgrading back to `Taint::Clean`).
    #[test]
    fn join_taint_semilattice_axioms_and_monotonic_accumulation(
        a in arb_taint(),
        b in arb_taint(),
        c in arb_taint(),
        sequence in proptest::collection::vec(arb_taint(), 1..=64),
    ) {
        // Semilattice axioms.
        prop_assert_eq!(join_taint(a, a), a);
        prop_assert_eq!(join_taint(a, b), join_taint(b, a));
        prop_assert_eq!(join_taint(join_taint(a, b), c), join_taint(a, join_taint(b, c)));

        // Bottom (Clean) identity and Top (TimeDependent) absorption.
        prop_assert_eq!(join_taint(Taint::Clean, a), a);
        prop_assert_eq!(join_taint(a, Taint::Clean), a);
        prop_assert_eq!(join_taint(Taint::TimeDependent, a), Taint::TimeDependent);
        prop_assert_eq!(join_taint(a, Taint::TimeDependent), Taint::TimeDependent);

        // Upper-bound & non-clean preservation.
        let ab = join_taint(a, b);
        prop_assert!(taint_rank(ab) >= taint_rank(a));
        prop_assert!(taint_rank(ab) >= taint_rank(b));
        if a != Taint::Clean || b != Taint::Clean {
            prop_assert_ne!(ab, Taint::Clean);
        }

        // Monotonic accumulation across a SlotCell + RunFrame slot.
        let Ok(mut frame) = RunFrame::new(RunId::new(9), StepIdx::ZERO, 1, 1) else {
            return Err(TestCaseError::fail("RunFrame::new failed"));
        };
        let slot = SlotIdx::new(0);
        let mut cell = SlotCell::empty();
        let mut ever_non_clean = false;

        for (step, incoming) in sequence.into_iter().enumerate() {
            let before = cell.taint().unwrap_or(Taint::Clean);
            let joined = join_taint(before, incoming);

            let before_rank = taint_rank(before);
            let incoming_rank = taint_rank(incoming);
            let joined_rank = taint_rank(joined);

            prop_assert!(joined_rank >= before_rank);
            prop_assert!(joined_rank >= incoming_rank);
            if incoming_rank > before_rank {
                prop_assert!(joined_rank > before_rank);
                prop_assert_eq!(joined, incoming);
            } else {
                prop_assert_eq!(joined, before);
            }

            if ever_non_clean {
                prop_assert_ne!(joined, Taint::Clean);
            }
            if joined != Taint::Clean {
                ever_non_clean = true;
            }

            let val = SlotValue::I64(i64::try_from(step).unwrap_or(0));
            cell = SlotCell::value(val, joined);
            prop_assert_eq!(frame.write_slot_with_taint(slot, val, joined), Ok(()));
            prop_assert_eq!(frame.read_slot(slot), Ok(&val));
            prop_assert_eq!(frame.read_taint(slot), Ok(joined));
            prop_assert_eq!(cell.taint(), Some(joined));
        }
    }
}
