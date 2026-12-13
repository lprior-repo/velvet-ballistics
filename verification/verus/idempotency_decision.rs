//      at crates/vb_storage/src/admission.rs:123-135
//      at crates/vb_validate/src/idempotency_contract.rs:38-83
//                                              crates/vb_core/src/action/contract.rs:9-33)
//                                              crates/vb_core/src/action/contract.rs:59-71)
// `ActionId` crates/vb_core/src/ids/mod.rs:52)
//                                              crates/vb_validate/src/idempotency_contract.rs:38-86)
//                                              crates/vb_storage/src/admission.rs:123-135)
//                                              crates/vb_validate/src/idempotency_contract.rs:38-83)
use vstd::prelude::*;

verus! {

#[path = "extern_idempotency_decision.rs"]
mod production;

pub use production::{
    ActionContract,
    ActionId,
    Idempotency,
    IdempotencyContractViolation,
    RetrySafety,
    SideEffect,
    is_contract_idempotency_accepted,
    is_statically_idempotent_contract,
};

// `crates/vb_storage/src/admission.rs:123-135` and
// `crates/vb_validate/src/idempotency_contract.rs:38-83`.
pub open spec fn prod_has_external_side_effect(side_effect: SideEffect) -> bool {
    match side_effect {
        SideEffect::None => false,
        SideEffect::Writes | SideEffect::Sends | SideEffect::Creates | SideEffect::Destroys => true,
    }
}

// at `crates/vb_storage/src/admission.rs:123-135`. Returns true iff the
pub open spec fn spec_is_contract_idempotency_accepted(
    side_effect: SideEffect,
    retry_safety: RetrySafety,
    idempotency: Idempotency,
) -> bool {
    if side_effect == SideEffect::None {
        true
    } else if retry_safety == RetrySafety::Unsafe {
        false
    } else if matches!(idempotency, Idempotency::AtLeastOnceExternal | Idempotency::DeterministicPure) {
        false
    } else if matches!(retry_safety, RetrySafety::Safe | RetrySafety::KeyRequired) && idempotency
        == Idempotency::IdempotentExternal {
        true
    } else {
        false
    }
}

// at `crates/vb_validate/src/idempotency_contract.rs:38-83`. Returns
pub open spec fn spec_is_statically_idempotent_contract(
    side_effect: SideEffect,
    retry_safety: RetrySafety,
    idempotency: Idempotency,
) -> Result<(), IdempotencyContractViolation> {
    if side_effect == SideEffect::None {
        Ok(())
    } else if retry_safety == RetrySafety::Unsafe {
        Err(
            IdempotencyContractViolation::SideEffectingRetryUnsafe {
                action: ActionId(0),
                side_effect,
                retry_safety: RetrySafety::Unsafe,
                idempotency,
            },
        )
    } else if idempotency == Idempotency::AtLeastOnceExternal {
        Err(
            IdempotencyContractViolation::SideEffectingAtLeastOnceExternal {
                action: ActionId(0),
                side_effect,
                retry_safety,
                idempotency: Idempotency::AtLeastOnceExternal,
            },
        )
    } else if idempotency == Idempotency::DeterministicPure {
        Err(
            IdempotencyContractViolation::SideEffectingDeterministicPure {
                action: ActionId(0),
                side_effect,
                retry_safety,
                idempotency: Idempotency::DeterministicPure,
            },
        )
    } else if matches!(retry_safety, RetrySafety::Safe | RetrySafety::KeyRequired) && idempotency
        == Idempotency::IdempotentExternal {
        Ok(())
    } else {
        Err(
            IdempotencyContractViolation::InvalidContract {
                action: ActionId(0),
                side_effect,
                retry_safety,
                idempotency,
            },
        )
    }
}

pub open spec fn parity_predicate(
    side_effect: SideEffect,
    retry_safety: RetrySafety,
    idempotency: Idempotency,
) -> bool {
    spec_is_contract_idempotency_accepted(side_effect, retry_safety, idempotency)
        == match spec_is_statically_idempotent_contract(side_effect, retry_safety, idempotency) {
        Ok(()) => true,
        Err(_) => false,
    }
}

// `crates/vb_storage/src/admission.rs:123-135`.
pub assume_specification[ production::is_contract_idempotency_accepted ](
    contract: &ActionContract,
) -> (result: bool)
    ensures
        result == spec_is_contract_idempotency_accepted(
            contract.side_effect,
            contract.retry_safety,
            contract.idempotency,
        ),
;

// production body at `crates/vb_validate/src/idempotency_contract.rs:38-83`.
pub assume_specification[ production::is_statically_idempotent_contract ](
    contract: &ActionContract,
) -> (result: Result<(), IdempotencyContractViolation>)
    ensures
        match (
            result,
            spec_is_statically_idempotent_contract(
                contract.side_effect,
                contract.retry_safety,
                contract.idempotency,
            ),
        ) {
            (Ok(()), Ok(())) => true,
            (Err(_), Err(_)) => true,
            _ => false,
        },
;

// `crates/vb_storage/src/admission.rs:129` and
// `crates/vb_validate/src/idempotency_contract.rs:46`.
pub proof fn proof_none_side_effect_always_accepted(
    side_effect: SideEffect,
    retry_safety: RetrySafety,
    idempotency: Idempotency,
)
    requires
        side_effect == SideEffect::None,
    ensures
        spec_is_contract_idempotency_accepted(side_effect, retry_safety, idempotency) == true,
        spec_is_statically_idempotent_contract(side_effect, retry_safety, idempotency) is Ok,
{
    reveal(spec_is_contract_idempotency_accepted);
    reveal(spec_is_statically_idempotent_contract);
    assert(spec_is_contract_idempotency_accepted(side_effect, retry_safety, idempotency));
    assert(spec_is_statically_idempotent_contract(side_effect, retry_safety, idempotency) is Ok);
}

// `crates/vb_storage/src/admission.rs:130` and
// `crates/vb_validate/src/idempotency_contract.rs:141-148`.
pub proof fn proof_side_effecting_unsafe_rejected(
    side_effect: SideEffect,
    retry_safety: RetrySafety,
    idempotency: Idempotency,
)
    requires
        prod_has_external_side_effect(side_effect),
        retry_safety == RetrySafety::Unsafe,
    ensures
        spec_is_contract_idempotency_accepted(side_effect, retry_safety, idempotency) == false,
        spec_is_statically_idempotent_contract(side_effect, retry_safety, idempotency) is Err,
{
    reveal(spec_is_contract_idempotency_accepted);
    reveal(spec_is_statically_idempotent_contract);
    assert(!spec_is_contract_idempotency_accepted(side_effect, retry_safety, idempotency));
    assert(spec_is_statically_idempotent_contract(side_effect, retry_safety, idempotency) is Err);
}

// `crates/vb_storage/src/admission.rs:131` and
// `crates/vb_validate/src/idempotency_contract.rs:55-62`.
pub proof fn proof_side_effecting_at_least_once_rejected(
    side_effect: SideEffect,
    retry_safety: RetrySafety,
    idempotency: Idempotency,
)
    requires
        prod_has_external_side_effect(side_effect),
        retry_safety != RetrySafety::Unsafe,
        idempotency == Idempotency::AtLeastOnceExternal,
    ensures
        spec_is_contract_idempotency_accepted(side_effect, retry_safety, idempotency) == false,
        spec_is_statically_idempotent_contract(side_effect, retry_safety, idempotency) is Err,
{
    reveal(spec_is_contract_idempotency_accepted);
    reveal(spec_is_statically_idempotent_contract);
    assert(!spec_is_contract_idempotency_accepted(side_effect, retry_safety, idempotency));
    assert(spec_is_statically_idempotent_contract(side_effect, retry_safety, idempotency) is Err);
}

// `crates/vb_storage/src/admission.rs:131` and
// `crates/vb_validate/src/idempotency_contract.rs:157-164`.
pub proof fn proof_side_effecting_deterministic_pure_rejected(
    side_effect: SideEffect,
    retry_safety: RetrySafety,
    idempotency: Idempotency,
)
    requires
        prod_has_external_side_effect(side_effect),
        retry_safety != RetrySafety::Unsafe,
        idempotency == Idempotency::DeterministicPure,
    ensures
        spec_is_contract_idempotency_accepted(side_effect, retry_safety, idempotency) == false,
        spec_is_statically_idempotent_contract(side_effect, retry_safety, idempotency) is Err,
{
    reveal(spec_is_contract_idempotency_accepted);
    reveal(spec_is_statically_idempotent_contract);
    assert(!spec_is_contract_idempotency_accepted(side_effect, retry_safety, idempotency));
    assert(spec_is_statically_idempotent_contract(side_effect, retry_safety, idempotency) is Err);
}

// `crates/vb_storage/src/admission.rs:132` and
// `crates/vb_validate/src/idempotency_contract.rs:165-167`.
pub proof fn proof_side_effecting_idempotent_external_safe_accepted(
    side_effect: SideEffect,
    retry_safety: RetrySafety,
    idempotency: Idempotency,
)
    requires
        prod_has_external_side_effect(side_effect),
        retry_safety == RetrySafety::Safe || retry_safety == RetrySafety::KeyRequired,
        idempotency == Idempotency::IdempotentExternal,
    ensures
        spec_is_contract_idempotency_accepted(side_effect, retry_safety, idempotency) == true,
        spec_is_statically_idempotent_contract(side_effect, retry_safety, idempotency) is Ok,
{
    reveal(spec_is_contract_idempotency_accepted);
    reveal(spec_is_statically_idempotent_contract);
    assert(spec_is_contract_idempotency_accepted(side_effect, retry_safety, idempotency));
    assert(spec_is_statically_idempotent_contract(side_effect, retry_safety, idempotency) is Ok);
}

pub proof fn proof_storage_validate_parity(
    side_effect: SideEffect,
    retry_safety: RetrySafety,
    idempotency: Idempotency,
)
    ensures
        parity_predicate(side_effect, retry_safety, idempotency),
{
    reveal(spec_is_contract_idempotency_accepted);
    reveal(spec_is_statically_idempotent_contract);
    reveal(parity_predicate);
    assert(parity_predicate(side_effect, retry_safety, idempotency));
}

pub exec fn storage_is_contract_idempotency_accepted(contract: &ActionContract) -> (result: bool)
    ensures
        result == spec_is_contract_idempotency_accepted(
            contract.side_effect,
            contract.retry_safety,
            contract.idempotency,
        ),
{
    is_contract_idempotency_accepted(contract)
}

pub exec fn validate_is_statically_idempotent_contract(contract: &ActionContract) -> (result:
    Result<(), IdempotencyContractViolation>)
    ensures
        match (
            result,
            spec_is_statically_idempotent_contract(
                contract.side_effect,
                contract.retry_safety,
                contract.idempotency,
            ),
        ) {
            (Ok(()), Ok(())) => true,
            (Err(_), Err(_)) => true,
            _ => false,
        },
{
    is_statically_idempotent_contract(contract)
}

fn main() {
}

}
