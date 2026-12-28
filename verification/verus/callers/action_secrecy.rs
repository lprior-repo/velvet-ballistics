const CALLS: [&str; 1] = ["action_secrecy::derive"];

#[path = "crates/vb_core/src/action/validation.rs"]
mod validation_pins {
pub const fn propagate_action_taint(idempotency: Idempotency, input_taint: Taint) -> Taint {
    let at_least_once = match idempotency {
        Idempotency::DeterministicPure | Idempotency::IdempotentExternal => false,
        Idempotency::AtLeastOnceExternal => true,
    };
    let secret = matches!(input_taint, Taint::Secret);
    let derived = matches!(input_taint, Taint::DerivedFromSecret);
    if super::action_secrecy::derive(at_least_once, secret, derived) {
        Taint::DerivedFromSecret
    } else {
        input_taint
    }
}

}
