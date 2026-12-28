const CALLS: [&str; 1] = ["key_round::absorb"];

#[path = "crates/vb_core/src/action/ticket.rs"]
mod ticket {
fn compute_action_idempotency_key(
    run: RunId,
    run_attempt: u16,
    seq: SeqNo,
    action: ActionId,
) -> u128 {
    let key = key_round::absorb(
        u128::from(run.get()),
        0x6c62_272e_07bb_0143,
        u128::from(run_attempt),
    );
    let key = key_round::absorb(key, 0x3b4f_1a5b_6c2d_8e7f, u128::from(seq.get()));
    key_round::absorb(key, 0x5bd1_e995_6c7b_4d3a, u128::from(action.get()))
}

fn compute_step_action_key(
    run: RunId,
    run_attempt: u16,
    step: StepIdx,
    seq: SeqNo,
    action: ActionId,
) -> u128 {
    key_round::absorb(
        compute_action_idempotency_key(run, run_attempt, seq, action),
        STEP_MULTIPLIER,
        u128::from(step.get()),
    )
}
}
