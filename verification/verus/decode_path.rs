#[path = "../../crates/vb_storage/src/decode_path.rs"]
mod decode_path;
use vstd::prelude::*;
verus! {
struct Frame { kind: u16, schema_one: bool, stable: Option<u16>, legacy: Option<u16>, shared: bool }
spec fn fallback(f: Frame) -> bool {
    f.stable != Some(f.kind) && f.schema_one && f.legacy.is_some() && (f.legacy == Some(f.kind) || f.shared)
}
spec fn reads(f: Frame, carrier: u16) -> bool {
    f.kind != carrier && (f.stable == Some(f.kind) || fallback(f))
}

/// An ambiguous frame never uses a legacy interpretation ahead of an exact
/// stable match. A forbidden carrier terminates the prefix even on a match.
fn prefix(frames: Vec<Frame>, carrier: u16) -> (cut: usize)
    ensures cut <= frames@.len(),
        forall|j: int| 0 <= j < cut ==> reads(#[trigger] frames@[j],carrier),
        cut < frames@.len() ==> !reads(frames@[cut as int],carrier),
{
    let mut i = 0usize;
    while i < frames.len()
        invariant i <= frames@.len(),
            forall|j: int| 0 <= j < i ==> reads(#[trigger] frames@[j],carrier),
        decreases frames@.len() - i,
    {
        let f = &frames[i];
        if !decode_path::ordinary(f.kind, carrier) { return i; }
        if f.stable.is_none() || !decode_path::stable(f.kind, f.stable.unwrap()) {
            if f.legacy.is_none() || !decode_path::legacy(f.schema_one, f.kind, f.legacy.unwrap(), f.shared) { return i; }
            assert(fallback(*f));
        }
        i += 1;
    }
    i
}
}
