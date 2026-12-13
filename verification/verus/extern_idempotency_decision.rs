#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

#[path = "production_inner/idempotency_decision_production.rs"]
pub mod prod;

verus! {

pub use prod::{
    is_contract_idempotency_accepted,
    is_statically_idempotent_contract,
    ActionContract,
    ActionId,
    Idempotency,
    IdempotencyContractViolation,
    RetrySafety,
    SideEffect,
};

}
