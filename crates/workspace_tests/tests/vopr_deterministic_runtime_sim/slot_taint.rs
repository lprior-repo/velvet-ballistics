//! SlotCell and join_taint monotonicity simulation.

use std::sync::Arc;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use vb_core::action::{Idempotency, propagate_action_taint};
use vb_core::capability::CapabilitySet;
use vb_core::errors::CoreError;
use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, SlotIdx, StepIdx};
use vb_core::value::{SlotCell, SlotValue, Taint, join_taint};
use vb_runtime::journal::{RuntimeJournalEvent, VolatileRuntimeJournal};
use vb_runtime::runtime::Runtime;
use vb_runtime::taint::{ResolvedNodeTaintInput, resolved_node_output_taint};

use super::common::*;

// =============================================================================
// 3. VOPR SlotCell & join_taint Monotonicity Simulation (512 deterministic seeds)
// =============================================================================

#[test]
fn vopr_slot_cell_and_join_taint_monotonicity_simulation() -> SimResult<()> {
    let contract = make_action_contract()?;

    for seed in 0..SEED_COUNT {
        let mut rng = StdRng::seed_from_u64(seed);

        // Phase A: Algebraic semilattice laws on randomized taint triples.
        for _ in 0..16 {
            let a = pick_taint(&mut rng, &ALL_TAINTS)?;
            let b = pick_taint(&mut rng, &ALL_TAINTS)?;
            let c = pick_taint(&mut rng, &ALL_TAINTS)?;

            let ab = join_taint(a, b);
            let ba = join_taint(b, a);
            ensure(
                ab == ba,
                format!("seed {seed}: join_taint not commutative for ({a:?}, {b:?})"),
            )?;
            ensure(
                join_taint(ab, c) == join_taint(a, join_taint(b, c)),
                format!("seed {seed}: join_taint not associative for ({a:?}, {b:?}, {c:?})"),
            )?;
            ensure(
                join_taint(a, a) == a,
                format!("seed {seed}: join_taint not idempotent for {a:?}"),
            )?;
            ensure(
                join_taint(Taint::Clean, a) == a && join_taint(a, Taint::Clean) == a,
                format!("seed {seed}: Taint::Clean not identity for {a:?}"),
            )?;
            ensure(
                taint_rank(ab) >= taint_rank(a) && taint_rank(ab) >= taint_rank(b),
                format!(
                    "seed {seed}: join_taint({a:?}, {b:?}) = {ab:?} violated rank monotonicity"
                ),
            )?;
            if a != Taint::Clean || b != Taint::Clean {
                ensure(
                    ab != Taint::Clean,
                    format!("seed {seed}: join_taint({a:?}, {b:?}) silently downgraded to Clean"),
                )?;
            }
        }

        // Phase B: Randomized SlotCell + RunFrame + resolved_node_output_taint + propagate_action_taint sequences.
        let slot_count: u16 = rng.random_range(4..=10);
        let slot_len = usize::from(slot_count);
        let mut cells: Vec<SlotCell> = vec![SlotCell::empty(); slot_len];
        let mut ever_tainted_above_clean: Vec<bool> = vec![false; slot_len];
        let mut high_water_rank: Vec<u8> = vec![0; slot_len];
        let mut frame = RunFrame::new(
            RunId::new(seed.saturating_add(1)),
            StepIdx::ZERO,
            2,
            slot_count,
        )
        .map_err(|err| format!("seed {seed}: RunFrame::new failed: {err:?}"))?;

        // Verify uninitialized SlotCell & RunFrame invariants before writes.
        for idx in 0..slot_len {
            let slot_u16 = u16::try_from(idx).map_err(|_| "slot index overflow")?;
            let slot = SlotIdx::new(slot_u16);
            let Some(cell) = cells.get(idx) else {
                return Err("cell index out of bounds".into());
            };
            ensure(
                !cell.is_initialized() && cell.value_ref().is_none() && cell.taint().is_none(),
                format!("seed {seed}: empty SlotCell at {idx} exposed value or taint"),
            )?;
            ensure(
                frame.read_taint(slot) == Err(CoreError::SlotUninitialized { slot }),
                format!("seed {seed}: uninitialized RunFrame slot {idx} allowed read_taint"),
            )?;
            let probe_taint = pick_taint(&mut rng, &NON_CLEAN_TAINTS)?;
            ensure(
                frame.write_taint(slot, probe_taint) == Err(CoreError::SlotUninitialized { slot }),
                format!(
                    "seed {seed}: uninitialized RunFrame slot {idx} allowed detached write_taint"
                ),
            )?;
        }

        let steps: usize = rng.random_range(24..=48);
        for step in 0..steps {
            let target_idx = rng.random_range(0..slot_len);
            let target_slot =
                SlotIdx::new(u16::try_from(target_idx).map_err(|_| "slot idx overflow")?);
            let current_taint = cells
                .get(target_idx)
                .and_then(SlotCell::taint)
                .unwrap_or(Taint::Clean);

            let op: u8 = rng.random_range(0..3);
            let next_taint = match op {
                // Direct join_taint accumulation with a random incoming taint.
                0 => {
                    let incoming = pick_taint(&mut rng, &ALL_TAINTS)?;
                    join_taint(current_taint, incoming)
                }
                // Multi-contributor node output taint join via vb_runtime::taint.
                1 => {
                    let contrib_len: usize = rng.random_range(1..=4);
                    let mut contributors: Vec<Taint> =
                        Vec::with_capacity(contrib_len.saturating_add(1));
                    contributors.push(current_taint);
                    for _ in 0..contrib_len {
                        let src_idx = rng.random_range(0..slot_len);
                        let src_taint = cells
                            .get(src_idx)
                            .and_then(SlotCell::taint)
                            .unwrap_or(Taint::Clean);
                        let extra = if rng.random_range(0..2u8) == 0 {
                            src_taint
                        } else {
                            pick_taint(&mut rng, &ALL_TAINTS)?
                        };
                        contributors.push(extra);
                    }
                    // Independent expectation computed BEFORE contributors are
                    // moved into the node input: resolved_node_output_taint must
                    // equal the join of every contributor taint, i.e. the
                    // contributor holding the strictly highest rank (ranks are
                    // unique per variant, so no two distinct taints tie).
                    // Computed from taint_rank rather than join_taint so the
                    // check does not reuse the production fold it verifies.
                    let (expected_taint, expected_rank) = contributors
                        .iter()
                        .map(|&contributor| (contributor, taint_rank(contributor)))
                        .fold((Taint::Clean, 0u8), |(best_taint, best_rank), (taint, rank)| {
                            if rank > best_rank {
                                (taint, rank)
                            } else {
                                (best_taint, best_rank)
                            }
                        });

                    let node_input = match rng.random_range(0..3u8) {
                        0 => ResolvedNodeTaintInput::eval_expr(contributors).map_err(|err| {
                            format!("seed {seed}: eval_expr input failed: {err:?}")
                        })?,
                        1 => ResolvedNodeTaintInput::build_object(contributors).map_err(|err| {
                            format!("seed {seed}: build_object input failed: {err:?}")
                        })?,
                        _ => ResolvedNodeTaintInput::build_list(contributors).map_err(|err| {
                            format!("seed {seed}: build_list input failed: {err:?}")
                        })?,
                    };
                    let resolved = resolved_node_output_taint(&node_input).map_err(|err| {
                        format!("seed {seed}: resolved_node_output_taint failed: {err:?}")
                    })?;
                    ensure(
                        resolved == expected_taint,
                        format!(
                            "seed {seed} step {step}: resolved_node_output_taint {resolved:?} != max-rank contributor {expected_taint:?} (rank {expected_rank})"
                        ),
                    )?;
                    resolved
                }
                // Action taint propagation joined with current slot taint.
                _ => {
                    let idem_idx = rng.random_range(0..ALL_IDEMPOTENCY.len());
                    let idempotency = ALL_IDEMPOTENCY
                        .get(idem_idx)
                        .copied()
                        .ok_or("idempotency index out of bounds")?;
                    let input_taint = pick_taint(&mut rng, &ALL_TAINTS)?;
                    let propagated = propagate_action_taint(idempotency, input_taint);

                    // Exact per-policy expectation grounded in
                    // vb_core/src/action/validation.rs `propagate_action_taint`:
                    // DeterministicPure / IdempotentExternal propagate the input
                    // taint unchanged; AtLeastOnceExternal maps Clean -> Clean
                    // and every other input -> DerivedFromSecret.
                    //
                    // REVIEW FLAG (Random/TimeDependent conflict): MASTER §47's
                    // "Propagation by Operation" table and §19 (Action ABI)
                    // describe AtLeastOnceExternal in terms of Secret /
                    // DerivedFromSecret inputs only, while MASTER §68 rule 6
                    // says "when any input is tainted". The implementation maps
                    // Random (rank 3) and TimeDependent (rank 4) inputs to
                    // DerivedFromSecret (rank 1) — a rank downgrade consistent
                    // with §68 rule 6 but not covered by the §47/§19 wording.
                    // This test pins the implementation behavior; the MASTER
                    // wording should be reconciled separately (either widen the
                    // §47 table and §19 sentence to name Random and
                    // TimeDependent, or change the propagation rule).
                    let expected_propagated = match idempotency {
                        Idempotency::DeterministicPure | Idempotency::IdempotentExternal => {
                            input_taint
                        }
                        Idempotency::AtLeastOnceExternal => match input_taint {
                            Taint::Clean => Taint::Clean,
                            _ => Taint::DerivedFromSecret,
                        },
                        _ => input_taint,
                    };
                    ensure(
                        propagated == expected_propagated,
                        format!(
                            "seed {seed} step {step}: propagate_action_taint({idempotency:?}, {input_taint:?}) = {propagated:?} != expected {expected_propagated:?}"
                        ),
                    )?;

                    join_taint(current_taint, propagated)
                }
            };

            let val = SlotValue::I64(i64::try_from(step).unwrap_or(0));
            let new_cell = SlotCell::value(val, next_taint);
            ensure(
                new_cell.is_initialized()
                    && new_cell.value_ref() == Some(&val)
                    && new_cell.taint() == Some(next_taint),
                format!("seed {seed} step {step}: SlotCell::value accessors inconsistent"),
            )?;

            if let Some(slot_ref) = cells.get_mut(target_idx) {
                *slot_ref = new_cell;
            } else {
                return Err("cell index out of bounds".into());
            }

            frame
                .write_slot_with_taint(target_slot, val, next_taint)
                .map_err(|err| {
                    format!("seed {seed} step {step}: write_slot_with_taint failed: {err:?}")
                })?;
            let observed_taint = frame
                .read_taint(target_slot)
                .map_err(|err| format!("seed {seed} step {step}: read_taint failed: {err:?}"))?;
            ensure(
                observed_taint == next_taint,
                format!(
                    "seed {seed} step {step}: RunFrame taint {observed_taint:?} != SlotCell taint {next_taint:?}"
                ),
            )?;

            let new_rank = taint_rank(next_taint);
            let prev_high = high_water_rank.get(target_idx).copied().unwrap_or(0);
            ensure(
                new_rank >= prev_high,
                format!(
                    "seed {seed} step {step}: slot {target_idx} taint rank regressed from {prev_high} to {new_rank} ({next_taint:?})"
                ),
            )?;
            if let Some(hw) = high_water_rank.get_mut(target_idx) {
                *hw = new_rank;
            }

            let was_tainted = ever_tainted_above_clean
                .get(target_idx)
                .copied()
                .unwrap_or(false);
            if was_tainted {
                ensure(
                    next_taint != Taint::Clean,
                    format!(
                        "seed {seed} step {step}: slot {target_idx} was tainted above Clean and silently downgraded to Clean"
                    ),
                )?;
            } else if next_taint != Taint::Clean
                && let Some(flag) = ever_tainted_above_clean.get_mut(target_idx)
            {
                *flag = true;
            }
        }

        // Phase C: End-to-end Runtime ActionOutputReady taint persistence check (every 8th seed = 64 seeds).
        if (seed & 7) == 0 {
            let journal = Arc::new(VolatileRuntimeJournal::new());
            let mut runtime = Runtime::new(sim_shard_count()?, sim_shard_config(), journal.clone())
                .map_err(|err| format!("seed {seed}: runtime construction failed: {err:?}"))?;
            let run = RunId::new(seed.saturating_add(500_000));
            let digest_byte = u8::try_from(seed & 0x7F).unwrap_or(1);
            let wf = make_retryable_action_workflow(digest_byte, 1)?;
            runtime
                .submit_direct_with_inputs_grants_and_contracts(
                    run,
                    wf,
                    Box::from([(SlotIdx::ZERO, SlotValue::I64(1))]),
                    CapabilitySet::empty(),
                    Box::from([contract.clone()]),
                )
                .map_err(|err| format!("seed {seed}: taint runtime submit failed: {err:?}"))?;
            tick_ok(&mut runtime, "taint runtime dispatch tick")?;

            let ticket = runtime
                .lookup_pending_action_ticket(run, 0)
                .ok_or_else(|| format!("seed {seed}: expected pending ticket for taint run"))?;
            let chosen_taint = pick_taint(&mut rng, &NON_CLEAN_TAINTS)?;
            let out = make_action_output(SlotValue::I64(42), chosen_taint)?;
            runtime
                .complete_action_with_output(ticket, out)
                .map_err(|err| format!("seed {seed}: taint action completion failed: {err:?}"))?;
            tick_ok(&mut runtime, "taint runtime completion tick")?;

            let events = journal
                .snapshot()
                .map_err(|err| format!("seed {seed}: taint journal snapshot failed: {err:?}"))?;
            let persisted_taint = events.iter().find_map(|event| match event {
                RuntimeJournalEvent::ActionCompletedEnvelope {
                    ticket: ev_ticket,
                    taint,
                    ..
                } if *ev_ticket == ticket => Some(*taint),
                _ => None,
            });
            ensure(
                persisted_taint == Some(chosen_taint),
                format!(
                    "seed {seed}: ActionCompletedEnvelope persisted taint {persisted_taint:?} != expected {chosen_taint:?}"
                ),
            )?;
        }
    }

    Ok(())
}
