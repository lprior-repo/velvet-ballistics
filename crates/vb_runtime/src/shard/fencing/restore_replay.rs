use super::*;
use vb_core::{ActionId, SeqNo, StepIdx};

const RUN: RunId = RunId::new(7);
const PEER: RunId = RunId::new(8);

fn failed_call(restart: bool, peer: bool) -> crate::RuntimeResult<(FencingTokens, ActionTicket)> {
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
    let saved = tokens.issued[&RUN];
    assert_eq!((saved.tickets, saved.cost), (1, 1));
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
    assert_eq!(tokens.issued.get(&RUN), Some(&saved));
    Ok((tokens, first))
}

fn replay(restart: bool, peer: bool, abort: bool) -> crate::RuntimeResult<String> {
    let (mut tokens, mut retry) = failed_call(restart, peer)?;
    let proposed = tokens.prepare_mint(RUN)?;
    if abort {
        // No durable append, so the candidate was never published.
        assert_eq!(tokens.prepare_mint(RUN)?, proposed);
    }
    assert!(tokens.accepts(RUN, 1));
    assert!(!tokens.accepts(RUN, proposed));
    retry.attempt = 2;
    retry.fencing_token = proposed;
    retry.idempotency_key = 99;
    let key = tokens.retried_key(&retry);
    retry.idempotency_key = key;
    tokens.restore(RUN, proposed);
    tokens.count_issue(&retry);
    assert!(!tokens.accepts(RUN, 1));
    assert!(tokens.accepts(RUN, proposed));
    if peer {
        assert!(tokens.accepts(PEER, 9));
        assert!(!tokens.accepts(PEER, proposed));
    }
    let issued = tokens.issued[&RUN];
    assert_eq!(issued.last, call(&retry));
    Ok(format!(
        "{proposed}|{key}|{}|{}",
        issued.tickets, issued.cost
    ))
}

#[test]
fn failed_retry_replays_tlc_rows() -> crate::RuntimeResult<()> {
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
    assert_eq!(
        rows,
        include_str!("../../../tests/fixtures/fencing_restore.txt")
    );
    Ok(())
}
