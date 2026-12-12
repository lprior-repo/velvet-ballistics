
#![forbid(unsafe_code)]

use vb_core::action::{ActionContract, Idempotency, RetrySafety, SideEffect};
use vb_core::ids::ActionId;
use vb_validate::idempotency_contract::is_statically_idempotent_contract;

#[kani::proof]
#[kani::unwind(6)]
fn is_statically_idempotent_contract() {
    let side_effects = [
        SideEffect::None,
        SideEffect::Writes,
        SideEffect::Sends,
        SideEffect::Creates,
        SideEffect::Destroys,
    ];

    let retry_safeties = [RetrySafety::Safe, RetrySafety::KeyRequired, RetrySafety::Unsafe];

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

                let result1 = is_statically_idempotent_contract(&contract);
                let result2 = is_statically_idempotent_contract(&contract);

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
