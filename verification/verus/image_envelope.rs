#[path = "../../crates/vb_runtime/src/recovery/image/envelope.rs"]
mod envelope;

use envelope::{Head, Refusal};
use vstd::prelude::*;

verus! {

/// Reads the images of a run from the newest to the oldest. Whatever the bytes say about
/// themselves, the one it goes on from is no longer than allowed, was written by code with the
/// same format and the same rules, and its body and digest lie inside it and fill it. No
/// length in a damaged head makes it read outside the bytes.
fn first_usable(images: &[(Head, u64)], ours: Head, max: u64) -> (out: Option<(usize, u64)>)
    ensures out matches Some((at, end)) ==> at < images@.len()
        && images@[at as int].1 <= max
        && images@[at as int].0.format == ours.format
        && images@[at as int].0.rules == ours.rules
        && 14 <= end && end + 32 == images@[at as int].1,
{
    let mut at: usize = 0;
    while at < images.len()
        invariant at <= images@.len(),
        decreases images@.len() - at,
    {
        let (found, total) = images[at];
        if let Ok(end) = envelope::body_end(found, ours, total, max, 14, 32) {
            return Some((at, end));
        }
        at += 1;
    }
    None
}

/// An image that this code writes is one that it reads: nothing it stores is lost to its own
/// checks unless it is too large.
fn reads_what_it_wrote(body: u64, ours: Head, max: u64) -> (out: bool)
    requires body <= u32::MAX,
    ensures out <==> 14 + body + 32 <= max,
{
    let written = Head { format: ours.format, rules: ours.rules, body };
    let total = 14 + body + 32;
    envelope::body_end(written, ours, total, max, 14, 32).is_ok()
}

}
