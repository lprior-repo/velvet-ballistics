use super::*;
use crate::test_assertions::TestResult;
use vb_core::{ActionId, SeqNo, StepIdx};

const RUN: RunId = RunId::new(7);
const PEER: RunId = RunId::new(8);

impl FencingTokens {
    // A recovered timer must reserve room before admission, not just on publication.
    pub(in crate::shard) fn failed_slot_snapshot(
        &self,
        run: RunId,
    ) -> (usize, Option<ActionTicket>) {
        (self.failed.capacity(), self.failed.get(&run).copied())
    }
}

fn failed_call(restart: bool, peer: bool) -> TestResult<(FencingTokens, ActionTicket)> {
    let mut tokens = FencingTokens::new();
    let first = ActionTicket {
        run: RUN,
        step: StepIdx::new(1),
        seq: SeqNo::new(4),
        action: ActionId::new(2),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 41,
        capacity: 2,
        fencing_token: tokens.prepare_mint(RUN)?,
    };
    tokens.restore(RUN, first.fencing_token);
    tokens.count_issue(&first);
    let saved = *tokens.issued.get(&RUN).ok_or("missing issued receipt")?;
    check_assert_eq!((saved.tickets, saved.cost), (1, 1));
    if restart {
        tokens = FencingTokens::new();
    }
    if peer {
        tokens.restore(PEER, 9);
    }
    if restart {
        tokens.restore(RUN, first.fencing_token);
        tokens.restore_issued(RUN, saved);
    }
    tokens.remember_failed(first)?;
    check_assert_eq!(tokens.issued.get(&RUN), Some(&saved));
    Ok((tokens, first))
}

fn replay(restart: bool, peer: bool, abort: bool) -> TestResult<String> {
    let (mut tokens, mut retry) = failed_call(restart, peer)?;
    let proposed = tokens.prepare_mint(RUN)?;
    if abort {
        // No durable append, so the candidate was never published.
        check_assert_eq!(tokens.prepare_mint(RUN)?, proposed);
    }
    check_condition!(tokens.accepts(RUN, 1));
    check_condition!(!tokens.accepts(RUN, proposed));
    retry.attempt = 2;
    retry.fencing_token = proposed;
    retry.idempotency_key = 99;
    let key = tokens.retried_key(&retry);
    retry.idempotency_key = key;
    tokens.restore(RUN, proposed);
    tokens.count_issue(&retry);
    check_condition!(!tokens.accepts(RUN, 1));
    check_condition!(tokens.accepts(RUN, proposed));
    if peer {
        check_condition!(tokens.accepts(PEER, 9));
        check_condition!(!tokens.accepts(PEER, proposed));
    }
    let issued = *tokens.issued.get(&RUN).ok_or("missing issued receipt")?;
    check_assert_eq!(issued.last, call(&retry));
    Ok(format!(
        "{proposed}|{key}|{}|{}",
        issued.tickets, issued.cost
    ))
}

#[test]
fn failed_retry_replays_tlc_rows() -> TestResult<()> {
    let mut rows = String::new();
    for restart in [false, true] {
        for peer in [false, true] {
            for abort in [false, true] {
                let input = [restart, peer, abort].map(u8::from);
                let output = replay(restart, peer, abort)?;
                rows.push_str(&format!("{}{}{}|{output}\n", input[0], input[1], input[2]));
            }
        }
    }
    check_assert_eq!(
        rows,
        include_str!("../../../tests/fixtures/fencing_restore.txt")
    );
    Ok(())
}

#[test]
fn older_restore_changes_authority_without_lowering_the_next_fence() -> TestResult<()> {
    let mut tokens = FencingTokens::new();
    tokens.restore(RUN, 10);
    tokens.restore(RUN, 0);
    check_condition!(tokens.accepts(RUN, 10));
    tokens.restore(RUN, 7);
    check_condition!(!tokens.accepts(RUN, 10));
    check_condition!(tokens.accepts(RUN, 7));
    tokens.remove(RUN);
    let next = tokens.prepare_mint(RUN)?;
    check_assert_eq!(next, 11);
    tokens.restore(RUN, next);
    check_condition!(tokens.accepts(RUN, 11));
    Ok(())
}

#[test]
fn exhausted_counter_survives_lower_restore_and_removal() -> TestResult {
    let mut tokens = FencingTokens::new();
    tokens.restore(RUN, u64::MAX);
    tokens.restore(RUN, 1);
    check_condition!(!tokens.accepts(RUN, u64::MAX));
    check_condition!(tokens.accepts(RUN, 1));
    tokens.remove(RUN);
    check_assert_eq!(
        tokens.prepare_mint(RUN),
        Err(crate::RuntimeError::UnsupportedOperation {
            operation: "action_fencing_exhausted",
        })
    );
    check_condition!(tokens.accepts(RUN, 0));
    check_condition!(tokens.accepts(RUN, u64::MAX));
    check_condition!(tokens.accepts(RUN, 1));
    Ok(())
}

#[test]
fn forgotten_publication_still_bounds_mint_after_stale_restore() -> TestResult<()> {
    let mut tokens = FencingTokens::new();
    tokens.restore(RUN, 2);
    let published = tokens.prepare_mint(RUN)?;
    tokens.restore(RUN, published);
    check_condition!(!tokens.accepts(RUN, 2));
    tokens.remove(RUN);
    tokens.restore(RUN, 0);
    tokens.restore(RUN, 1);
    let next = tokens.prepare_mint(RUN)?;
    check_assert_eq!(next, 4);
    tokens.restore(RUN, next);
    check_condition!(tokens.accepts(RUN, 4));
    check_condition!(!tokens.accepts(RUN, published));
    Ok(())
}
