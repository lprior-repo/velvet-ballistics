//! Fencing token, epoch, and attempt monotonicity simulation.

use std::sync::Arc;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use vb_core::action::{
    ActionTicket, RetryPolicy, action_ticket_has_valid_key, compute_action_idempotency_key,
};
use vb_core::capability::CapabilitySet;
use vb_core::ids::{RunId, SlotIdx};
use vb_core::value::{SlotValue, Taint};
use vb_runtime::RuntimeError;
use vb_runtime::journal::VolatileRuntimeJournal;
use vb_runtime::runtime::Runtime;

use super::common::*;

// =============================================================================
// 1. VOPR Fencing Token / Epoch / Attempt Simulation (512 deterministic seeds)
// =============================================================================

struct FencingRunTracker {
    run: RunId,
    max_attempts: u16,
    current_ticket: Option<ActionTicket>,
    retired_tickets: Vec<ActionTicket>,
    completed: bool,
    failed: bool,
}

#[test]
fn vopr_fencing_token_epoch_attempt_simulation() -> SimResult<()> {
    let contract = make_action_contract()?;
    let mut total_tokens_minted: u64 = 0;
    let mut total_stale_rejections: u64 = 0;
    let mut total_valid_completions: u64 = 0;

    for seed in 0..SEED_COUNT {
        let mut rng = StdRng::seed_from_u64(seed);
        let journal = Arc::new(VolatileRuntimeJournal::new());
        let mut runtime = Runtime::new(sim_shard_count()?, sim_shard_config(), journal.clone())
            .map_err(|err| format!("seed {seed}: runtime construction failed: {err:?}"))?;

        let run_count: usize = rng.random_range(1..=3);
        let mut trackers: Vec<FencingRunTracker> = Vec::with_capacity(run_count);
        let mut last_minted_token: u64 = 0;
        let base_run_id = seed
            .checked_mul(16)
            .and_then(|v| v.checked_add(1))
            .ok_or("run id overflow")?;

        for idx in 0..run_count {
            let max_attempts: u16 = rng.random_range(2..=3);
            let run_offset = u64::try_from(idx).map_err(|_| "run offset conversion failed")?;
            let run = RunId::new(
                base_run_id
                    .checked_add(run_offset)
                    .ok_or("run id addition overflow")?,
            );
            let digest_byte = u8::try_from(seed & 0x7F)
                .unwrap_or(1)
                .saturating_add(u8::try_from(idx).unwrap_or(0));
            let workflow = make_retryable_action_workflow(digest_byte, max_attempts)?;

            runtime
                .submit_direct_with_inputs_grants_and_contracts(
                    run,
                    workflow,
                    Box::from([(SlotIdx::ZERO, SlotValue::I64(i64::from(max_attempts)))]),
                    CapabilitySet::empty(),
                    Box::from([contract.clone()]),
                )
                .map_err(|err| format!("seed {seed}: submit failed for {run:?}: {err:?}"))?;
            tick_ok(&mut runtime, "initial action dispatch tick")?;

            let ticket = runtime
                .lookup_pending_action_ticket(run, 0)
                .ok_or_else(|| format!("seed {seed}: expected pending ticket for {run:?}"))?;

            ensure(
                ticket.fencing_token > last_minted_token,
                format!(
                    "seed {seed}: fencing token did not strictly increase ({} <= {})",
                    ticket.fencing_token, last_minted_token
                ),
            )?;
            ensure(
                action_ticket_has_valid_key(ticket),
                format!("seed {seed}: minted ticket failed idempotency key check"),
            )?;
            ensure(
                ticket.attempt == 1 && ticket.run_attempt == 1,
                format!(
                    "seed {seed}: expected attempt=1/run_attempt=1, got {}/{}",
                    ticket.attempt, ticket.run_attempt
                ),
            )?;

            last_minted_token = ticket.fencing_token;
            total_tokens_minted = total_tokens_minted.saturating_add(1);

            trackers.push(FencingRunTracker {
                run,
                max_attempts,
                current_ticket: Some(ticket),
                retired_tickets: Vec::new(),
                completed: false,
                failed: false,
            });
        }

        let steps: usize = rng.random_range(6..=12);
        for step in 0..steps {
            let pick = rng.random_range(0..trackers.len());
            let Some(tracker) = trackers.get_mut(pick) else {
                return Err(format!("seed {seed}: tracker index {pick} out of bounds").into());
            };

            let op: u8 = rng.random_range(0..5);
            match tracker.current_ticket {
                Some(current) => match op {
                    // Case 0: Stale or forged non-zero fencing token on same invocation.
                    0 => {
                        let bad_token =
                            if current.fencing_token > 1 && rng.random_range(0..2u8) == 0 {
                                rng.random_range(1..current.fencing_token)
                            } else {
                                let bump: u64 = rng.random_range(1..=64);
                                current.fencing_token.saturating_add(bump)
                            };
                        let forged = ActionTicket {
                            fencing_token: bad_token,
                            ..current
                        };

                        let journal_before = journal
                            .snapshot()
                            .map_err(|err| format!("seed {seed}: snapshot failed: {err:?}"))?;

                        if rng.random_range(0..2u8) == 0 {
                            let out = make_action_output(SlotValue::I64(77), Taint::Clean)?;
                            runtime
                                .complete_action_with_output(forged, out)
                                .map_err(|err| {
                                    format!(
                                        "seed {seed} step {step}: enqueue forged token failed: {err:?}"
                                    )
                                })?;
                        } else {
                            runtime
                                .fail_action(forged, make_failure(RetryPolicy::Retryable, Taint::Clean))
                                .map_err(|err| {
                                    format!(
                                        "seed {seed} step {step}: enqueue forged fail failed: {err:?}"
                                    )
                                })?;
                        }

                        let tick_res = runtime.tick_all();
                        ensure(
                            tick_res
                                == Err(RuntimeError::StaleFencingToken {
                                    incoming: bad_token,
                                }),
                            format!(
                                "seed {seed} step {step}: expected StaleFencingToken({bad_token}), got {tick_res:?}"
                            ),
                        )?;

                        let journal_after = journal
                            .snapshot()
                            .map_err(|err| format!("seed {seed}: snapshot failed: {err:?}"))?;
                        ensure(
                            journal_before == journal_after,
                            format!(
                                "seed {seed} step {step}: journal mutated on stale fencing token"
                            ),
                        )?;
                        ensure(
                            runtime.lookup_pending_action_ticket(tracker.run, 0) == Some(current),
                            format!(
                                "seed {seed} step {step}: pending ticket altered on stale fencing token"
                            ),
                        )?;
                        total_stale_rejections = total_stale_rejections.saturating_add(1);
                    }
                    // Case 1: Stale prior attempt ticket or forged run_attempt epoch.
                    1 => {
                        let journal_before = journal
                            .snapshot()
                            .map_err(|err| format!("seed {seed}: snapshot failed: {err:?}"))?;
                        let out = make_action_output(SlotValue::I64(88), Taint::Clean)?;

                        let stale_ticket = if let Some(old_idx) =
                            (!tracker.retired_tickets.is_empty())
                                .then(|| rng.random_range(0..tracker.retired_tickets.len()))
                        {
                            tracker
                                .retired_tickets
                                .get(old_idx)
                                .copied()
                                .ok_or("retired ticket index out of bounds")?
                        } else {
                            let bad_run_attempt: u16 = if rng.random_range(0..2u8) == 0 {
                                0
                            } else {
                                current.run_attempt.saturating_add(rng.random_range(1..=10))
                            };
                            ActionTicket {
                                run_attempt: bad_run_attempt,
                                idempotency_key: compute_action_idempotency_key(
                                    current.run,
                                    bad_run_attempt,
                                    current.seq,
                                    current.action,
                                ),
                                fencing_token: 0,
                                ..current
                            }
                        };

                        let complete_res = runtime.complete_action_with_output(stale_ticket, out);
                        ensure(
                            complete_res.is_err(),
                            format!(
                                "seed {seed} step {step}: stale/forged epoch ticket was accepted: {stale_ticket:?}"
                            ),
                        )?;

                        let journal_after = journal
                            .snapshot()
                            .map_err(|err| format!("seed {seed}: snapshot failed: {err:?}"))?;
                        ensure(
                            journal_before == journal_after,
                            format!(
                                "seed {seed} step {step}: journal mutated on rejected epoch ticket"
                            ),
                        )?;
                        ensure(
                            runtime.lookup_pending_action_ticket(tracker.run, 0) == Some(current),
                            format!(
                                "seed {seed} step {step}: pending ticket altered on rejected epoch ticket"
                            ),
                        )?;
                        total_stale_rejections = total_stale_rejections.saturating_add(1);
                    }
                    // Case 2 & 3: Retryable failure advancing attempt & minting a fresh fencing token.
                    2 | 3 => {
                        runtime
                            .fail_action(
                                current,
                                make_failure(RetryPolicy::Retryable, Taint::Clean),
                            )
                            .map_err(|err| {
                                format!("seed {seed} step {step}: fail_action failed: {err:?}")
                            })?;
                        tick_ok(&mut runtime, "retry failure tick")?;

                        tracker.retired_tickets.push(current);

                        if let Some(next_ticket) =
                            runtime.lookup_pending_action_ticket(tracker.run, 0)
                        {
                            ensure(
                                current.attempt < tracker.max_attempts,
                                format!(
                                    "seed {seed} step {step}: exhausted retry left pending ticket"
                                ),
                            )?;
                            ensure(
                                next_ticket.fencing_token > last_minted_token,
                                format!(
                                    "seed {seed} step {step}: retry fencing token did not strictly increase ({} <= {})",
                                    next_ticket.fencing_token, last_minted_token
                                ),
                            )?;
                            ensure(
                                action_ticket_has_valid_key(next_ticket),
                                format!("seed {seed} step {step}: retry ticket key invalid"),
                            )?;

                            // Grounded in the engine retry ticket (vb_runtime
                            // engine/action `retry_ticket`, `next_retry_attempt`,
                            // `next_retry_sequence`): the per-action attempt
                            // advances by exactly one via checked_add, the seq
                            // advances by exactly one, and run_attempt — the
                            // durable run epoch — must NOT change on an
                            // action-level retry. The idempotency key is
                            // recomputed from the unchanged run_attempt and the
                            // new seq, so a retry that bumped run_attempt (or
                            // reused the seq) fails the exact key check below.
                            let expected_attempt = current
                                .attempt
                                .checked_add(1)
                                .ok_or_else(|| {
                                    format!("seed {seed} step {step}: attempt overflow on retry")
                                })?;
                            ensure(
                                next_ticket.attempt == expected_attempt,
                                format!(
                                    "seed {seed} step {step}: retry attempt {} != expected {} from current {}",
                                    next_ticket.attempt, expected_attempt, current.attempt
                                ),
                            )?;
                            ensure(
                                next_ticket.run_attempt == current.run_attempt,
                                format!(
                                    "seed {seed} step {step}: action retry changed run_attempt {} -> {}",
                                    current.run_attempt, next_ticket.run_attempt
                                ),
                            )?;
                            let expected_seq = current
                                .seq
                                .checked_add(1)
                                .ok_or_else(|| {
                                    format!("seed {seed} step {step}: seq overflow on retry")
                                })?;
                            ensure(
                                next_ticket.seq == expected_seq,
                                format!(
                                    "seed {seed} step {step}: retry seq {} != expected {}",
                                    next_ticket.seq, expected_seq
                                ),
                            )?;
                            ensure(
                                next_ticket.idempotency_key
                                    == compute_action_idempotency_key(
                                        current.run,
                                        current.run_attempt,
                                        expected_seq,
                                        current.action,
                                    ),
                                format!(
                                    "seed {seed} step {step}: retry idempotency key not derived from unchanged run_attempt {} and seq {expected_seq}",
                                    current.run_attempt
                                ),
                            )?;

                            last_minted_token = next_ticket.fencing_token;
                            total_tokens_minted = total_tokens_minted.saturating_add(1);
                            tracker.current_ticket = Some(next_ticket);
                        } else {
                            tracker.current_ticket = None;
                            tracker.failed = true;
                        }
                    }
                    // Case 4: Valid completion (authentic token, or legacy zero-token recovery compatibility).
                    _ => {
                        let use_zero_compat = rng.random_range(0..8u8) == 0;
                        let valid_ticket = if use_zero_compat {
                            ActionTicket {
                                fencing_token: 0,
                                ..current
                            }
                        } else {
                            current
                        };
                        let counters_before = runtime.counters_snapshot();
                        let out = make_action_output(SlotValue::I64(42), Taint::Clean)?;
                        runtime
                            .complete_action_with_output(valid_ticket, out)
                            .map_err(|err| {
                                format!(
                                    "seed {seed} step {step}: valid completion enqueue failed: {err:?}"
                                )
                            })?;
                        tick_ok(&mut runtime, "valid completion tick")?;

                        let counters_after = runtime.counters_snapshot();
                        ensure(
                            counters_after.runs_completed
                                == counters_before.runs_completed.saturating_add(1),
                            format!(
                                "seed {seed} step {step}: runs_completed did not increment on valid ticket"
                            ),
                        )?;
                        ensure(
                            runtime
                                .lookup_pending_action_ticket(tracker.run, 0)
                                .is_none(),
                            format!(
                                "seed {seed} step {step}: pending ticket remained after valid completion"
                            ),
                        )?;
                        tracker.retired_tickets.push(current);
                        tracker.current_ticket = None;
                        tracker.completed = true;
                        total_valid_completions = total_valid_completions.saturating_add(1);
                    }
                },
                None => {
                    // Run is already terminal: any retired ticket completion must be rejected without mutating journal.
                    if let Some(old_ticket) = tracker.retired_tickets.last().copied() {
                        let journal_before = journal
                            .snapshot()
                            .map_err(|err| format!("seed {seed}: snapshot failed: {err:?}"))?;
                        let out = make_action_output(SlotValue::I64(13), Taint::Clean)?;
                        runtime
                            .complete_action_with_output(old_ticket, out)
                            .map_err(|err| {
                                format!(
                                    "seed {seed} step {step}: terminal stale enqueue failed: {err:?}"
                                )
                            })?;
                        let tick_res = runtime.tick_all();
                        ensure(
                            tick_res == Err(RuntimeError::RunNotFound),
                            format!(
                                "seed {seed} step {step}: expected RunNotFound on terminal run, got {tick_res:?}"
                            ),
                        )?;
                        let journal_after = journal
                            .snapshot()
                            .map_err(|err| format!("seed {seed}: snapshot failed: {err:?}"))?;
                        ensure(
                            journal_before == journal_after,
                            format!(
                                "seed {seed} step {step}: journal mutated by post-terminal stale ticket"
                            ),
                        )?;
                        total_stale_rejections = total_stale_rejections.saturating_add(1);
                    }
                }
            }
        }

        // Complete any remaining live runs to verify no token corruption across the whole seed.
        for tracker in &trackers {
            if let Some(current) = tracker.current_ticket {
                let out = make_action_output(SlotValue::I64(100), Taint::Clean)?;
                runtime
                    .complete_action_with_output(current, out)
                    .map_err(|err| {
                        format!("seed {seed}: final valid completion failed: {err:?}")
                    })?;
                tick_ok(&mut runtime, "final completion tick")?;
                total_valid_completions = total_valid_completions.saturating_add(1);
            } else {
                ensure(
                    tracker.completed || tracker.failed,
                    format!("seed {seed}: tracker without ticket must be completed or failed"),
                )?;
            }
        }
    }

    ensure(
        total_tokens_minted >= SEED_COUNT,
        format!("expected at least {SEED_COUNT} minted tokens, got {total_tokens_minted}"),
    )?;
    ensure(
        total_stale_rejections > 0 && total_valid_completions > 0,
        format!(
            "simulation must exercise both stale rejections ({total_stale_rejections}) and valid completions ({total_valid_completions})"
        ),
    )?;
    Ok(())
}
