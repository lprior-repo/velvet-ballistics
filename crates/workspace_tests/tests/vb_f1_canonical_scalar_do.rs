#![forbid(unsafe_code)]

mod vb_f1_scalar_do_support;

#[path = "vb_f1_canonical_scalar_do/do_action.rs"]
mod do_action;
#[path = "vb_f1_canonical_scalar_do/negative.rs"]
mod negative;
#[path = "vb_f1_canonical_scalar_do/positive.rs"]
mod positive;
#[path = "vb_f1_canonical_scalar_do/type_identity.rs"]
mod type_identity;
