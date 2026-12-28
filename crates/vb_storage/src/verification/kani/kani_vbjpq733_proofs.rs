#![forbid(unsafe_code)]

use crate::recovery::UnsupportedRecoveryState;

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_unsupported_union_all_combos() {
    let a = UnsupportedRecoveryState {
        slot_values: kani::any(),
        slot_taint: kani::any(),
        action_payloads: kani::any(),
        pending_actions: kani::any(),
    };
    let b = UnsupportedRecoveryState {
        slot_values: kani::any(),
        slot_taint: kani::any(),
        action_payloads: kani::any(),
        pending_actions: kani::any(),
    };
    let u = a.union(b);
    assert_eq!(u.slot_values, a.slot_values || b.slot_values);
    assert_eq!(u.slot_taint, a.slot_taint || b.slot_taint);
    assert_eq!(u.action_payloads, a.action_payloads || b.action_payloads);
    assert_eq!(u.pending_actions, a.pending_actions || b.pending_actions);
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_unsupported_union_commutative() {
    let a = UnsupportedRecoveryState {
        slot_values: kani::any(),
        slot_taint: kani::any(),
        action_payloads: kani::any(),
        pending_actions: kani::any(),
    };
    let b = UnsupportedRecoveryState {
        slot_values: kani::any(),
        slot_taint: kani::any(),
        action_payloads: kani::any(),
        pending_actions: kani::any(),
    };
    kani::assert(a.union(b) == b.union(a), "production union is commutative");
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_unsupported_union_idempotent() {
    let a = UnsupportedRecoveryState {
        slot_values: kani::any(),
        slot_taint: kani::any(),
        action_payloads: kani::any(),
        pending_actions: kani::any(),
    };
    kani::assert(a.union(a) == a, "production union is idempotent");
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_unsupported_union_supported_identity() {
    let a = UnsupportedRecoveryState {
        slot_values: kani::any(),
        slot_taint: kani::any(),
        action_payloads: kani::any(),
        pending_actions: kani::any(),
    };
    kani::assert(
        a.union(UnsupportedRecoveryState::SUPPORTED) == a,
        "SUPPORTED right identity",
    );
    kani::assert(
        UnsupportedRecoveryState::SUPPORTED.union(a) == a,
        "SUPPORTED left identity",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_is_fully_supported_supported_constant() {
    kani::assert(
        UnsupportedRecoveryState::SUPPORTED.is_fully_supported(),
        "production SUPPORTED.is_fully_supported() == true",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_is_fully_supported_all_states() {
    let state = UnsupportedRecoveryState {
        slot_values: kani::any(),
        slot_taint: kani::any(),
        action_payloads: kani::any(),
        pending_actions: kani::any(),
    };
    let result = state.is_fully_supported();
    let expected =
        !state.slot_values && !state.slot_taint && !state.action_payloads && !state.pending_actions;
    kani::assert(
        result == expected,
        "production is_fully_supported matches all-false check",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_is_fully_supported_each_flag() {
    let s = UnsupportedRecoveryState::SUPPORTED;
    kani::assert(
        !UnsupportedRecoveryState {
            slot_values: true,
            ..s
        }
        .is_fully_supported(),
        "slot_values blocks",
    );
    kani::assert(
        !UnsupportedRecoveryState {
            slot_taint: true,
            ..s
        }
        .is_fully_supported(),
        "slot_taint blocks",
    );
    kani::assert(
        !UnsupportedRecoveryState {
            action_payloads: true,
            ..s
        }
        .is_fully_supported(),
        "action_payloads blocks",
    );
    kani::assert(
        !UnsupportedRecoveryState {
            pending_actions: true,
            ..s
        }
        .is_fully_supported(),
        "pending_actions blocks",
    );
}
