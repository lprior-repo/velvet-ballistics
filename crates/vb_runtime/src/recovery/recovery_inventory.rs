use super::event_wait::RecoveredOpenWaitEvent;
use super::*;
use vb_core::{ActionId, RunId, SeqNo};
use vb_storage::EventSeq;
use vb_storage::recovery::{RecoveredPendingAction, RecoveredStepEntry, RecoveryCannotResumeState};

type Case = Result<(), Box<dyn std::error::Error>>;

#[path = "recovery_inventory/durable.rs"]
mod durable;

const ROWS: &str = include_str!("../../tests/fixtures/recovery_inventory.hex");
const REASONS: [&str; 14] = [
    "resumable",
    "slot_values",
    "slot_taint",
    "action_payloads",
    "pending_actions",
    "pending_timers",
    "pending_asks",
    "workflow_missing",
    "store_missing",
    "action_attempts_missing",
    "admission_missing",
    "collect_states_missing",
    "action_contracts_missing",
    "action_abi_digests_missing",
];

#[test]
fn recovery_inventory_replays_every_tlc_refusal_mask() -> Case {
    let flags = ROWS.lines().next().ok_or("missing refusal masks")?;
    check_assert_eq!(flags.len(), 8192);
    for (mask, expected) in flags.chars().enumerate() {
        let has = |i: u32| mask & (1usize << i) != 0;
        let state = RecoveryCannotResumeState {
            slot_values: has(0),
            slot_taint: has(1),
            action_payloads: has(2),
            pending_actions: has(3),
            pending_timers: has(4),
            pending_asks: has(5),
            workflow_missing: has(6),
            store_missing: has(7),
            action_attempts_missing: has(8),
            admission_missing: has(9),
            collect_states_missing: has(10),
            action_contracts_missing: has(11),
            action_abi_digests_missing: has(12),
        };
        let class = usize::try_from(expected.to_digit(16).ok_or("invalid reason code")?)?;
        check_assert_eq!(state.is_resumable(), class == 0, "mask {mask:#x}");
        check_assert_eq!(
            Some(&state.unsupported_reason()),
            REASONS.get(class),
            "mask {mask:#x}"
        );
    }
    replay_seed_masks(flags)
}

fn replay_seed_masks(flags: &str) -> Case {
    use RecoveredStepState as S;
    let rows = ROWS.lines().nth(3).ok_or("missing seed masks")?;
    check_assert_eq!(rows.len(), 16 * 3 * 6_usize.pow(3) * 4);
    let states = [S::Running, S::Succeeded, S::Failed, S::Waiting, S::Asking];
    let mut seed = crate::recovery::tests::shape_validation_seed();
    seed.step_count = 3;
    for (ordinal, row) in rows.as_bytes().chunks_exact(4).enumerate() {
        let mask = usize::from_str_radix(std::str::from_utf8(row)?, 16)?;
        let unsupported = ordinal / (3 * 216);
        seed.unsupported.slot_values = unsupported & 1 != 0;
        seed.unsupported.slot_taint = unsupported & 2 != 0;
        seed.unsupported.action_payloads = unsupported & 4 != 0;
        seed.unsupported.pending_actions = unsupported & 8 != 0;
        seed.pending_actions.clear();
        for step in 0..u16::try_from(ordinal / 216 % 3)? {
            seed.pending_actions.push(RecoveredPendingAction {
                step: StepIdx::new(step),
                action: ActionId::new(1),
            });
        }
        seed.steps.clear();
        for (step, divisor) in [36, 6, 1].into_iter().enumerate() {
            let digit = ordinal / divisor % 6;
            if digit != 0 {
                seed.steps.push(RecoveredStepEntry {
                    step: StepIdx::new(u16::try_from(step)?),
                    state: states[digit - 1],
                });
            }
        }
        let refusal = seed.cannot_resume_state();
        let observed = (0..13).fold(0usize, |bits, i| {
            bits | (usize::from(refusal.flag_at(i)) << i)
        });
        check_assert_eq!(observed, mask, "seed {ordinal}");
        let code = flags
            .get(mask..=mask)
            .ok_or("invalid refusal mask offset")?;
        let class = usize::from_str_radix(code, 16)?;
        check_assert_eq!(
            refusal.unsupported_reason(),
            REASONS[class],
            "seed {ordinal}"
        );
        check_condition!(!refusal.is_resumable(), "raw seed {ordinal}");
    }
    Ok(())
}

fn boundary(
    kind: usize,
    run: RunId,
    step: StepIdx,
    seq: EventSeq,
) -> Result<RecoveredRunBoundary, &'static str> {
    use RecoveredRunBoundary as B;
    let timer = RecoveredTimerSuspension::new(step, seq, None);
    let ticket = ActionTicket {
        run,
        step,
        seq: SeqNo::ZERO,
        action: ActionId::new(1),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: vb_core::action::compute_action_idempotency_key(
            run,
            1,
            SeqNo::ZERO,
            ActionId::new(1),
        ),
        capacity: 1,
        fencing_token: 1,
    };
    Ok(match kind {
        0 => B::none(),
        1 => B::from_pending_action(RecoveredPendingActionTicket::new(
            seq,
            ticket,
            SlotIdx::ZERO,
            SlotIdx::new(1),
            WorkflowDigest::from_bytes([1; 32]),
        )),
        2 => B::from_open_ask(RecoveredOpenAsk::new(step, seq)),
        3 => B::from_open_wait_event(RecoveredOpenWaitEvent::new(step)),
        4 => B::from_retry_timer(RecoveredRetryTimer {
            step,
            generation: seq.get(),
            deadline_unix_ms: 42,
            delay_ms: 10,
            failed_ticket: ticket,
        }),
        5 => B::from_waiting_timer(timer),
        6 => B::from_timed_ask(timer),
        _ => return Err("unknown boundary"),
    })
}

#[test]
fn recovery_inventory_replays_every_tlc_boundary_classification() -> Case {
    use RecoveredStepState as S;
    let cases = ROWS.lines().nth(1).ok_or("missing boundary cases")?;
    check_assert_eq!(cases.len(), 420);
    let mut results = cases.chars();
    let mut pauses = durable::Pauses::open()?;
    let mut seed = crate::recovery::tests::shape_validation_seed();
    seed.summary.first_seq = EventSeq::new(2);
    seed.summary.last_seq = EventSeq::new(4);
    for kind in 0..7 {
        for state in [S::Running, S::Succeeded, S::Failed, S::Waiting, S::Asking] {
            seed.steps = vec![RecoveredStepEntry {
                step: StepIdx::ZERO,
                state,
            }];
            for step in [StepIdx::new(1), StepIdx::ZERO] {
                for seq in [1, 3, 5] {
                    let b = boundary(kind, seed.summary.run, step, EventSeq::new(seq))?;
                    for has_ticket in [false, true] {
                        seed.pending_actions.clear();
                        if has_ticket {
                            seed.pending_actions.push(RecoveredPendingAction {
                                step,
                                action: ActionId::new(1),
                            });
                        }
                        let expected = results
                            .next()
                            .and_then(|c| c.to_digit(16))
                            .ok_or("invalid boundary result")?;
                        let refusal = classify_full_recovery_resume(&seed, b, &[], None);
                        if step == StepIdx::ZERO && seq == 3 {
                            pauses.compare(kind, state, has_ticket, expected)?;
                        }
                        let actual = u32::from(refusal.pending_actions)
                            | (u32::from(refusal.pending_asks) << 1)
                            | (u32::from(refusal.pending_timers) << 2);
                        check_assert_eq!(
                            (actual, refusal.is_resumable()),
                            (expected, expected == 0),
                            "{kind}/{state:?}/{step:?}/{seq}/{has_ticket}"
                        );
                    }
                }
            }
        }
    }
    check_condition!(results.next().is_none());
    check_assert_eq!(pauses.compared, 4);
    Ok(())
}

#[test]
fn recovery_inventory_includes_both_endpoints_but_no_row_of_a_reversed_span() -> Case {
    let mut seed = crate::recovery::tests::shape_validation_seed();
    for (first, last) in [(2, 4), (4, 2), (0, 0), (u64::MAX, u64::MAX)] {
        seed.summary.first_seq = EventSeq::new(first);
        seed.summary.last_seq = EventSeq::new(last);
        for kind in [1, 2, 5, 6] {
            for seq in [first, last] {
                let b = boundary(kind, seed.summary.run, StepIdx::ZERO, EventSeq::new(seq))?;
                let state = classify_full_recovery_resume(&seed, b, &[], None);
                check_assert_eq!(state.is_resumable(), first <= last);
                check_assert_eq!(state.pending_actions, first > last && kind == 1);
                check_assert_eq!(state.pending_asks, first > last && matches!(kind, 2 | 6));
                check_assert_eq!(state.pending_timers, first > last && kind == 5);
            }
        }
    }
    Ok(())
}
