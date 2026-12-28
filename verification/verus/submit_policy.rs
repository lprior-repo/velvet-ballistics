#[path = "../../crates/vb_ipc/src/server/handlers/submit_policy.rs"]
mod submit_policy;

use submit_policy::Kind;
use vstd::prelude::*;
verus! {

/// A successful decode always passes the subsequent typed admission gate.
/// Two different wire commands can never both consume the same envelope.
fn stages(command: Kind, other: Kind, payload: Kind) -> (checks: (bool, bool, bool))
    ensures
        checks.0 ==> checks.1,
        checks.0 && checks.2 ==> command == other,
        checks.0 ==> payload != Kind::Other,
        checks.1 && payload == command ==> checks.0,
{
    (submit_policy::accepts(command, Some(payload)),
     submit_policy::accepts(command, None),
     submit_policy::accepts(other, Some(payload)))
}
}
