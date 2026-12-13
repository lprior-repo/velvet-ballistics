#![forbid(unsafe_code)]
//! VB-IPC-DECODE-002: check the wire length against the caller's actual bound.

use crate::{IpcCommand, IpcError, IpcFrameHeader, MaxPayloadBytes};
use std::num::NonZeroUsize;

fn arbitrary_limit() -> MaxPayloadBytes {
    let raw: usize = kani::any();
    MaxPayloadBytes::new(NonZeroUsize::new(raw).unwrap_or(NonZeroUsize::MIN))
}

fn check_length(payload_len: u32, limit: MaxPayloadBytes, exceeds: bool) {
    let raw: u16 = kani::any();
    let Ok(command) = IpcCommand::from_u16(raw) else {
        kani::assert(false, "wire IDs including unknown commands must parse");
        return;
    };
    let flags = if exceeds { kani::any() } else { 0 };
    let header = IpcFrameHeader::new(command, flags, kani::any(), payload_len);
    let Ok(bytes) = header.encode() else {
        kani::assert(false, "every fixed-length header must encode");
        return;
    };
    let result = IpcFrameHeader::decode(&bytes, limit);
    if exceeds {
        kani::assert(
            matches!(result, Err(IpcError::PayloadTooLarge { actual, limit: bound })
                if usize::try_from(payload_len) == Ok(actual) && bound == limit.get()),
            "oversize must precede flag validation and report the exact length and bound",
        );
    } else {
        kani::assert(result == Ok(header), "in-bound header must roundtrip");
    }
}

#[kani::proof]
fn kani_ipc_header_rejects_oversize_payload() {
    let limit = arbitrary_limit();
    let len: u32 = kani::any();
    kani::assume(usize::try_from(len).is_ok_and(|n| n > limit.get()));
    kani::cover!(len == u32::MAX, "maximum wire length rejected");
    check_length(len, limit, true);
}

#[kani::proof]
fn kani_ipc_header_accepts_within_bound() {
    let limit = arbitrary_limit();
    let len: u32 = kani::any();
    kani::assume(usize::try_from(len).is_ok_and(|n| n <= limit.get()));
    kani::cover!(len == 0, "empty payload accepted");
    kani::cover!(len == u32::MAX, "largest payload fits a large enough bound");
    check_length(len, limit, false);
}

#[kani::proof]
fn kani_ipc_header_rejects_exactly_over_limit() {
    let limit = arbitrary_limit();
    let len = limit
        .get()
        .checked_add(1)
        .and_then(|n| u32::try_from(n).ok());
    if let Some(len) = len {
        kani::cover!(true, "first oversized wire length exists");
        check_length(len, limit, true);
    }
}

#[kani::proof]
fn kani_ipc_header_accepts_exactly_at_limit() {
    let limit = arbitrary_limit();
    if let Ok(len) = u32::try_from(limit.get()) {
        kani::cover!(true, "limit representable on the wire");
        check_length(len, limit, false);
    }
}

#[kani::proof]
fn kani_ipc_header_rejects_any_payload_when_max_zero() {
    // A zero limit is unrepresentable; one byte is the smallest permitted limit.
    let len: u32 = kani::any();
    kani::assume(len > 1);
    check_length(len, MaxPayloadBytes::new(NonZeroUsize::MIN), true);
}

#[kani::proof]
fn kani_ipc_header_accepts_large_with_large_max() {
    let len: u32 = kani::any();
    kani::assume(len >= 1_000_000);
    kani::assume(usize::try_from(len).is_ok_and(|n| n <= MaxPayloadBytes::DEFAULT.get()));
    check_length(len, MaxPayloadBytes::DEFAULT, false);
}
