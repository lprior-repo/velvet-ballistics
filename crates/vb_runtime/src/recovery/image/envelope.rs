#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The numbers at the head of an image.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Head {
    pub(super) format: u16,
    pub(super) rules: u32,
    pub(super) body: u64,
}

/// Why the bytes are no image that this code may go on from.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    TooLarge,
    /// Written in another format.
    Format,
    /// Written by code that replays rows in another way.
    Rules,
    /// Cut short, or longer than it says.
    Length,
}

/// The place of the body of an image of `total` bytes: right behind the head, with the
/// digest right behind it and nothing else.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out matches Ok(end) ==> total <= max && found.format == ours.format
        && found.rules == ours.rules && end == head_len + found.body && total == end + digest_len,
    out is Err ==> total > max || found.format != ours.format || found.rules != ours.rules
        || total != head_len + found.body + digest_len,
    out matches Err(Refusal::Format) ==> found.format != ours.format,
    out matches Err(Refusal::Rules) ==> found.format == ours.format && found.rules != ours.rules,
))]
pub(super) const fn body_end(
    found: Head,
    ours: Head,
    total: u64,
    max: u64,
    head_len: u64,
    digest_len: u64,
) -> Result<u64, Refusal> {
    if total > max {
        return Err(Refusal::TooLarge);
    }
    if found.format != ours.format {
        return Err(Refusal::Format);
    }
    if found.rules != ours.rules {
        return Err(Refusal::Rules);
    }
    let Some(end) = head_len.checked_add(found.body) else {
        return Err(Refusal::Length);
    };
    match end.checked_add(digest_len) {
        Some(whole) if whole == total => Ok(end),
        _ => Err(Refusal::Length),
    }
}
