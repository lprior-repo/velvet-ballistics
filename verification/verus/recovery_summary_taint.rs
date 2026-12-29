#[path = "../../crates/vb_storage/src/recovery/replay/summary/hydrate/taint/metadata.rs"]
mod metadata;

use metadata::Extra;
use vstd::prelude::*;

verus! {

// One decoded value. The Rust caller supplies Secret as fallback. Byte decoding,
// value availability, slot capture and map replacement are outside this proof.
fn recover<T>(prior: bool, extra: Extra<T>, fallback: T) -> (out: Option<(T, bool)>)
    ensures
        out.is_none() <==> extra is Corrupt,
        match extra {
            Extra::Absent => out == Some((fallback, prior)),
            Extra::Envelope(t) => out == Some((t, prior)),
            Extra::LegacyFrame => out == Some((fallback, true)),
            Extra::Corrupt => out.is_none(),
        },
{
    match metadata::resolve(extra, fallback) {
        Some((taint, unsupported)) => Some((taint, metadata::after_write(prior, unsupported))),
        None => None,
    }
}

} // verus!
