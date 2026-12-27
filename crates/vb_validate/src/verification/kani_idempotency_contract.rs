#![forbid(unsafe_code)]

use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::ids::ActionId;

use crate::idempotency_contract::is_statically_idempotent_contract as static_check;

#[kani::proof]
#[kani::unwind(40)]
fn kani_decision_001_all_combinations() {
    let side_effects = [
        SideEffect::None,
        SideEffect::Writes,
        SideEffect::Sends,
        SideEffect::Creates,
        SideEffect::Destroys,
    ];
    let retry_safeties = [
        RetrySafety::Safe,
        RetrySafety::KeyRequired,
        RetrySafety::Unsafe,
    ];
    let idempotencies = [
        Idempotency::DeterministicPure,
        Idempotency::IdempotentExternal,
        Idempotency::AtLeastOnceExternal,
    ];

    let mut i = 0;
    while i < side_effects.len() {
        let side_effect = side_effects[i];
        let mut j = 0;
        while j < retry_safeties.len() {
            let retry_safety = retry_safeties[j];
            let mut k = 0;
            while k < idempotencies.len() {
                let idempotency = idempotencies[k];

                let contract = ActionContract {
                    id: ActionId::new(0),
                    name: ActionName::new("test-action").unwrap(),
                    input_slot_count: 1,
                    output_slot_count: 1,
                    max_input_bytes: 1024,
                    max_output_bytes: 1024,
                    timeout_ms: 1000,
                    side_effect,
                    retry_safety,
                    idempotency,
                    required_capabilities: Box::new([]),
                };

                let result1 = static_check(&contract);
                let result2 = static_check(&contract);

                kani::assert(
                    result1.is_ok() == result2.is_ok(),
                    "is_statically_idempotent_contract must be deterministic",
                );

                k = match k.checked_add(1) {
                    Some(n) => n,
                    None => break,
                };
            }
            j = match j.checked_add(1) {
                Some(n) => n,
                None => break,
            };
        }
        i = match i.checked_add(1) {
            Some(n) => n,
            None => break,
        };
    }
}

#[kani::proof]
#[kani::unwind(40)]
fn decision_table_ok_branch() {
    let retry_safeties = [
        RetrySafety::Safe,
        RetrySafety::KeyRequired,
        RetrySafety::Unsafe,
    ];
    let idempotencies = [
        Idempotency::DeterministicPure,
        Idempotency::IdempotentExternal,
        Idempotency::AtLeastOnceExternal,
    ];

    let mut j = 0;
    while j < retry_safeties.len() {
        let retry_safety = retry_safeties[j];
        let mut k = 0;
        while k < idempotencies.len() {
            let idempotency = idempotencies[k];

            let contract = ActionContract {
                id: ActionId::new(0),
                name: ActionName::new("test-action").unwrap(),
                input_slot_count: 0,
                output_slot_count: 0,
                max_input_bytes: 0,
                max_output_bytes: 0,
                timeout_ms: 0,
                side_effect: SideEffect::None,
                retry_safety,
                idempotency,
                required_capabilities: Box::new([]),
            };

            let result = static_check(&contract);
            kani::assert(
                result.is_ok(),
                "side_effect==None must be Ok regardless of retry/idempotency",
            );

            k = match k.checked_add(1) {
                Some(n) => n,
                None => break,
            };
        }
        j = match j.checked_add(1) {
            Some(n) => n,
            None => break,
        };
    }

    let side_effects_non_none = [
        SideEffect::Writes,
        SideEffect::Sends,
        SideEffect::Creates,
        SideEffect::Destroys,
    ];
    let safe_key_required = [RetrySafety::Safe, RetrySafety::KeyRequired];

    let mut i = 0;
    while i < side_effects_non_none.len() {
        let side_effect = side_effects_non_none[i];
        let mut r = 0;
        while r < safe_key_required.len() {
            let retry_safety = safe_key_required[r];

            let contract = ActionContract {
                id: ActionId::new(0),
                name: ActionName::new("test-action").unwrap(),
                input_slot_count: 1,
                output_slot_count: 1,
                max_input_bytes: 1024,
                max_output_bytes: 1024,
                timeout_ms: 1000,
                side_effect,
                retry_safety,
                idempotency: Idempotency::IdempotentExternal,
                required_capabilities: Box::new([]),
            };

            let result = static_check(&contract);
            kani::assert(
                result.is_ok(),
                "side_effect!=None with IdempotentExternal and Safe/KeyRequired must be Ok",
            );

            r = match r.checked_add(1) {
                Some(n) => n,
                None => break,
            };
        }
        i = match i.checked_add(1) {
            Some(n) => n,
            None => break,
        };
    }
}

#[kani::proof]
#[kani::unwind(40)]
fn decision_table_unsafe_rejected() {
    let side_effects_non_none = [
        SideEffect::Writes,
        SideEffect::Sends,
        SideEffect::Creates,
        SideEffect::Destroys,
    ];
    let idempotencies = [
        Idempotency::DeterministicPure,
        Idempotency::IdempotentExternal,
        Idempotency::AtLeastOnceExternal,
    ];

    let mut i = 0;
    while i < side_effects_non_none.len() {
        let side_effect = side_effects_non_none[i];
        let mut k = 0;
        while k < idempotencies.len() {
            let idempotency = idempotencies[k];

            let contract = ActionContract {
                id: ActionId::new(0),
                name: ActionName::new("test-action").unwrap(),
                input_slot_count: 1,
                output_slot_count: 1,
                max_input_bytes: 1024,
                max_output_bytes: 1024,
                timeout_ms: 1000,
                side_effect,
                retry_safety: RetrySafety::Unsafe,
                idempotency,
                required_capabilities: Box::new([]),
            };

            let result = static_check(&contract);
            kani::assert(result.is_err(), "side_effect!=None with Unsafe must be Err");
            if let Err(err) = &result {
                let reason = err.reason_category();
                kani::assert(
                    reason == "IDEMPOTENCY_RETRY_UNSAFE",
                    "Error must be IDEMPOTENCY_RETRY_UNSAFE",
                );
            }

            k = match k.checked_add(1) {
                Some(n) => n,
                None => break,
            };
        }
        i = match i.checked_add(1) {
            Some(n) => n,
            None => break,
        };
    }
}

#[kani::proof]
#[kani::unwind(40)]
fn decision_table_at_least_once_rejected() {
    let side_effects_non_none = [
        SideEffect::Writes,
        SideEffect::Sends,
        SideEffect::Creates,
        SideEffect::Destroys,
    ];
    let safe_key_required = [RetrySafety::Safe, RetrySafety::KeyRequired];

    let mut i = 0;
    while i < side_effects_non_none.len() {
        let side_effect = side_effects_non_none[i];
        let mut j = 0;
        while j < safe_key_required.len() {
            let retry_safety = safe_key_required[j];

            let contract = ActionContract {
                id: ActionId::new(0),
                name: ActionName::new("test-action").unwrap(),
                input_slot_count: 1,
                output_slot_count: 1,
                max_input_bytes: 1024,
                max_output_bytes: 1024,
                timeout_ms: 1000,
                side_effect,
                retry_safety,
                idempotency: Idempotency::AtLeastOnceExternal,
                required_capabilities: Box::new([]),
            };

            let result = static_check(&contract);
            kani::assert(
                result.is_err(),
                "side_effect!=None with AtLeastOnceExternal must be Err",
            );
            if let Err(err) = &result {
                let reason = err.reason_category();
                kani::assert(
                    reason == "IDEMPOTENCY_AT_LEAST_ONCE_EXTERNAL",
                    "Error must be IDEMPOTENCY_AT_LEAST_ONCE_EXTERNAL",
                );
            }

            j = match j.checked_add(1) {
                Some(n) => n,
                None => break,
            };
        }
        i = match i.checked_add(1) {
            Some(n) => n,
            None => break,
        };
    }
}

#[kani::proof]
#[kani::unwind(55)]
fn decision_table_deterministic_rejected() {
    let side_effects_non_none = [
        SideEffect::Writes,
        SideEffect::Sends,
        SideEffect::Creates,
        SideEffect::Destroys,
    ];
    let safe_key_required = [RetrySafety::Safe, RetrySafety::KeyRequired];

    let mut i = 0;
    while i < side_effects_non_none.len() {
        let side_effect = side_effects_non_none[i];
        let mut j = 0;
        while j < safe_key_required.len() {
            let retry_safety = safe_key_required[j];

            let contract = ActionContract {
                id: ActionId::new(0),
                name: ActionName::new("test-action").unwrap(),
                input_slot_count: 1,
                output_slot_count: 1,
                max_input_bytes: 1024,
                max_output_bytes: 1024,
                timeout_ms: 1000,
                side_effect,
                retry_safety,
                idempotency: Idempotency::DeterministicPure,
                required_capabilities: Box::new([]),
            };

            let result = static_check(&contract);
            kani::assert(
                result.is_err(),
                "side_effect!=None with DeterministicPure must be Err",
            );
            if let Err(err) = &result {
                let reason = err.reason_category();
                kani::assert(
                    reason == "IDEMPOTENCY_SIDE_EFFECTING_DETERMINISTIC_PURE",
                    "Error must be IDEMPOTENCY_SIDE_EFFECTING_DETERMINISTIC_PURE",
                );
            }

            j = match j.checked_add(1) {
                Some(n) => n,
                None => break,
            };
        }
        i = match i.checked_add(1) {
            Some(n) => n,
            None => break,
        };
    }
}
