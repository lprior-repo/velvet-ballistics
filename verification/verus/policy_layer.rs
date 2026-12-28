#[path = "../../crates/vb_runtime/src/policy/policy_layer.rs"]
mod policy_layer;

use vstd::prelude::*;

verus! {

use policy_layer::Layer;

pub(crate) fn reconfigure(emergency: bool, secret: bool, old: bool, new: bool) -> (out: (Layer, Layer))
    ensures emergency ==> out.0 == Layer::Emergency && out.1 == Layer::Emergency,
        secret ==> out.0 != Layer::Rule && out.1 != Layer::Rule,
        out.0 != out.1 ==> !secret && !emergency && old != new,
{
    (policy_layer::select(emergency, secret, old), policy_layer::select(emergency, secret, new))
}

} // verus!
