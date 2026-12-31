#![forbid(unsafe_code)]

use crate::action::{
    ActionContract, ActionFailure, ActionFailureCode, ActionName, ActionOutcome, ActionOutputReady,
    ActionTicket, Idempotency, IdempotencyViolation, RetryPolicy, RetrySafety, SideEffect,
    validate_action_outcome, validate_idempotency_key_ingredients,
};
use crate::frame::RunFrame;
use crate::ids::{ActionId, BlobId, RunId, SeqNo, SlotIdx, StepIdx};
use crate::value::{SlotValue, Taint};

const MAX_SYMBOLIC_SLOTS: u16 = 4;
const KANI_TEST_ACTION_NAME: &str = "test-action";

fn static_test_action_name() -> ActionName {
    ActionName::from_static_infallible(KANI_TEST_ACTION_NAME)
}

pub(crate) fn symbolic_contract_no_caps() -> ActionContract {
    ActionContract {
        id: ActionId::new(kani::any()),
        name: static_test_action_name(),
        input_slot_count: kani::any(),
        output_slot_count: kani::any(),
        max_input_bytes: kani::any(),
        max_output_bytes: kani::any(),
        timeout_ms: kani::any(),
        idempotency: symbolic_idempotency(),
        side_effect: symbolic_side_effect(),
        retry_safety: symbolic_retry_safety(),
        required_capabilities: Box::new([]),
    }
}

fn symbolic_side_effect() -> SideEffect {
    match kani::any::<u8>() {
        0 => SideEffect::None,
        1 => SideEffect::Writes,
        2 => SideEffect::Sends,
        3 => SideEffect::Creates,
        _ => SideEffect::Destroys,
    }
}

fn symbolic_retry_safety() -> RetrySafety {
    match kani::any::<u8>() {
        0 => RetrySafety::Safe,
        1 => RetrySafety::KeyRequired,
        _ => RetrySafety::Unsafe,
    }
}

fn symbolic_idempotency() -> Idempotency {
    match kani::any::<u8>() {
        0 => Idempotency::DeterministicPure,
        1 => Idempotency::IdempotentExternal,
        _ => Idempotency::AtLeastOnceExternal,
    }
}

fn bounded_nonzero_u16(max: u16) -> u16 {
    let value: u16 = kani::any();
    kani::assume(value > 0);
    kani::assume(value <= max);
    value
}

fn bounded_key_slot() -> SlotIdx {
    let raw: u16 = kani::any();
    kani::assume(raw < MAX_SYMBOLIC_SLOTS);
    SlotIdx::new(raw)
}

fn symbolic_failure_code() -> ActionFailureCode {
    match kani::any::<u8>() {
        0 => ActionFailureCode::Rejected,
        1 => ActionFailureCode::Timeout,
        2 => ActionFailureCode::RateLimited,
        3 => ActionFailureCode::ResourceExhausted,
        4 => ActionFailureCode::ExternalUnavailable,
        5 => ActionFailureCode::InvalidInput,
        6 => ActionFailureCode::PermissionDenied,
        7 => ActionFailureCode::Conflict,
        _ => ActionFailureCode::Unknown,
    }
}

fn symbolic_ticket() -> ActionTicket {
    ActionTicket {
        run: RunId::new(kani::any()),
        step: StepIdx::new(kani::any()),
        seq: SeqNo::new(kani::any()),
        action: ActionId::new(kani::any()),
        run_attempt: kani::any(),
        attempt: kani::any(),
        idempotency_key: kani::any(),
        capacity: kani::any(),
        fencing_token: kani::any(),
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn validate_action_outcome_certificate_stale_nonterminal() {
    let contract = symbolic_contract_no_caps();
    let outcome = ActionOutcome::Suspended(symbolic_ticket());
    let result = validate_action_outcome(&contract, &outcome);
    kani::cover!(
        matches!(result, Err(crate::action::ActionError::DispatchFailed)),
        "stale/nonterminal certificate covered"
    );
    kani::assert(result.is_err(), "nonterminal suspended outcome is rejected");
}

#[kani::proof]
#[kani::unwind(4)]
fn validate_action_outcome_certificate_rejects_undeclared_output() {
    let mut contract = symbolic_contract_no_caps();
    contract.output_slot_count = 0;
    let outcome = ActionOutcome::Ready(ActionOutputReady {
        output_slot: SlotIdx::new(0),
        value: SlotValue::I64(kani::any::<i64>()),
        taint: kani::any::<Taint>(),
        encoded_len: kani::any(),
    });
    let result = validate_action_outcome(&contract, &outcome);
    kani::cover!(
        matches!(
            result,
            Err(crate::action::ActionError::OutputSlotOutOfBounds { .. })
        ),
        "undeclared output certificate covered"
    );
    kani::assert(
        result.is_err(),
        "completion without a declared output is rejected",
    );
}

#[kani::proof]
#[kani::unwind(6)]
fn validate_action_outcome_symbolic_completion_matrix() {
    let mut contract = symbolic_contract_no_caps();
    let max_outputs = bounded_nonzero_u16(MAX_SYMBOLIC_SLOTS);
    contract.output_slot_count = max_outputs;
    let selector: u8 = kani::any();
    kani::assume(selector < 4);
    let output_slot = bounded_key_slot();
    let outcome = match selector {
        0 => ActionOutcome::Ready(ActionOutputReady {
            output_slot,
            value: kani::any::<SlotValue>(),
            taint: kani::any::<Taint>(),
            encoded_len: kani::any(),
        }),
        1 => ActionOutcome::Failed(ActionFailure {
            code: symbolic_failure_code(),
            retry_policy: RetryPolicy::Retryable,
            taint: kani::any::<Taint>(),
            detail: Some(BlobId::new(kani::any())),
            encoded_len: kani::any(),
        }),
        2 => ActionOutcome::Failed(ActionFailure {
            code: symbolic_failure_code(),
            retry_policy: RetryPolicy::NonRetryable,
            taint: kani::any::<Taint>(),
            detail: None,
            encoded_len: kani::any(),
        }),
        _ => ActionOutcome::Suspended(symbolic_ticket()),
    };

    let result = validate_action_outcome(&contract, &outcome);
    // This matrix always declares at least one output. Both terminal
    // variants must fit the output budget, while suspension is not terminal.
    let accepted = match &outcome {
        ActionOutcome::Ready(output) => output.encoded_len <= contract.max_output_bytes,
        ActionOutcome::Failed(failure) => failure.encoded_len <= contract.max_output_bytes,
        ActionOutcome::Suspended(_) => false,
    };
    kani::assert(
        result.is_ok() == accepted,
        "completion disposition follows terminal payload size",
    );
    kani::cover!(
        matches!(outcome, ActionOutcome::Ready(_)),
        "success certificate covered"
    );
    kani::cover!(
        matches!(
            outcome,
            ActionOutcome::Failed(ActionFailure {
                retry_policy: RetryPolicy::Retryable,
                ..
            })
        ),
        "retryable failure certificate covered"
    );
    kani::cover!(
        matches!(
            outcome,
            ActionOutcome::Failed(ActionFailure {
                retry_policy: RetryPolicy::NonRetryable,
                ..
            })
        ),
        "nonretryable failure certificate covered"
    );
    kani::cover!(
        matches!(outcome, ActionOutcome::Suspended(_)),
        "stale/nonterminal certificate covered"
    );
    kani::cover!(
        matches!(
            result,
            Err(crate::action::ActionError::PayloadTooLarge { .. })
        ),
        "oversized completion payload covered"
    );
}

#[kani::proof]
#[kani::unwind(6)]
#[kani::solver(z3)]
fn kani_action_ticket_has_valid_key() {
    let selector = kani::any::<u8>() % 4;
    let (run, seq, action) = match selector {
        0 => (0, 0, 0),
        1 => (1, 0, 1),
        2 => (0, 1, 2),
        _ => (255, 255, 255),
    };
    let run = RunId::new(run);
    let seq = SeqNo::new(seq);
    let action = ActionId::new(action);
    let run_attempt = kani::any();
    let step = StepIdx::new(kani::any());
    let legacy = crate::action::compute_action_idempotency_key(run, run_attempt, seq, action);
    let current = crate::action::compute_step_action_key(run, run_attempt, step, seq, action);
    // Keep the original flipped legacy input. Some tickets also have a
    // step-specific identity, so a change alone does not imply rejection.
    let source = kani::any::<u8>() % 4;
    let idempotency_key = match source {
        0 => legacy,
        1 => current,
        2 => legacy ^ 1,
        _ => kani::any(),
    };
    let ticket = ActionTicket {
        run,
        step,
        seq,
        action,
        run_attempt,
        attempt: kani::any(),
        idempotency_key,
        capacity: kani::any(),
        fencing_token: kani::any(),
    };
    let observed = crate::action::action_ticket_has_valid_key(ticket);
    if idempotency_key == legacy || idempotency_key == current {
        assert!(observed);
    } else {
        assert!(!observed);
    }
    kani::cover!(selector == 0, "zero ticket components");
    kani::cover!(selector == 3, "maximum representative components");
    kani::cover!(source == 0 && legacy != current && observed, "legacy only");
    kani::cover!(source == 1 && legacy != current && observed, "current only");
    kani::cover!(source == 2 && !observed, "changed legacy value rejected");
    kani::cover!(source == 3 && !observed, "unrecognized value");
}

// At most four initialized key slots. Check fixture writes so a failed setup
// cannot bypass the contract being proved.
fn check_key<const N: usize>(taints: [Taint; N], expected: Result<(), IdempotencyViolation>) {
    let Ok(mut frame) = RunFrame::new(RunId::new(kani::any()), StepIdx::new(0), 4, 4) else {
        kani::assert(false, "four-slot frame must construct");
        return;
    };
    let mut keys = [SlotIdx::new(0); N];
    for (index, taint) in taints.into_iter().enumerate() {
        let Ok(raw) = u16::try_from(index) else {
            kani::assert(false, "at most four keys");
            return;
        };
        let slot = SlotIdx::new(raw);
        keys[index] = slot;
        assert!(
            frame
                .write_slot_with_taint(slot, SlotValue::I64(kani::any()), taint)
                .is_ok()
        );
    }
    assert_eq!(
        validate_idempotency_key_ingredients(&keys, &frame),
        expected
    );
}

#[path = "verify_idempotency_all_clean.rs"]
mod verify_idempotency_all_clean;

#[path = "verify_idempotency_random_in_key.rs"]
mod verify_idempotency_random_in_key;

#[path = "verify_idempotency_secret_in_key.rs"]
mod verify_idempotency_secret_in_key;

#[path = "verify_idempotency_single_error.rs"]
mod verify_idempotency_single_error;

#[path = "verify_idempotency_time_in_key.rs"]
mod verify_idempotency_time_in_key;
