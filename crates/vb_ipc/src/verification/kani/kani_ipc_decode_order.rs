#![forbid(unsafe_code)]
#![cfg(kani)]
//! VB-IPC-POSTCARD-ENVELOPE-001: the first malformed field determines the error.

use crate::{IPC_HEADER_LEN, IPC_MAGIC, IPC_VERSION, IpcError, IpcFrameHeader, MaxPayloadBytes};

// Read the wire representation independently of the production cursor and encoder.
#[kani::proof]
#[kani::unwind(4)]
fn kani_harness_ipc_decode_order() {
    let bytes: [u8; IPC_HEADER_LEN] = kani::any();
    let [
        a,
        b,
        c,
        d,
        e,
        f,
        _,
        _,
        _,
        _,
        g,
        h,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        i,
        j,
        k,
        l,
    ] = bytes;
    let magic = u32::from_le_bytes([a, b, c, d]);
    let version = u16::from_le_bytes([e, f]);
    let reserved = u16::from_le_bytes([g, h]);
    let payload_len = u32::from_le_bytes([i, j, k, l]);
    let limit = MaxPayloadBytes::DEFAULT;
    let result = IpcFrameHeader::decode(&bytes, limit);
    if magic != IPC_MAGIC {
        kani::assert(
            result == Err(IpcError::InvalidMagic { actual: magic }),
            "magic first",
        );
    } else if version != IPC_VERSION {
        kani::assert(
            result == Err(IpcError::UnsupportedVersion { actual: version }),
            "version before body",
        );
    } else if reserved != 0 {
        kani::assert(
            result == Err(IpcError::ReservedNonZero { actual: reserved }),
            "reserved before payload",
        );
    } else if let Ok(actual) = usize::try_from(payload_len)
        && actual > limit.get()
    {
        kani::assert(
            result
                == Err(IpcError::PayloadTooLarge {
                    actual,
                    limit: limit.get(),
                }),
            "length before flags",
        );
    }
    kani::cover!(result.is_ok(), "decode succeeds");
    kani::cover!(
        matches!(result, Err(IpcError::InvalidMagic { .. })),
        "bad magic"
    );
    kani::cover!(
        matches!(result, Err(IpcError::UnsupportedVersion { .. })),
        "bad version"
    );
    kani::cover!(
        matches!(result, Err(IpcError::ReservedNonZero { .. })),
        "reserved bits"
    );
    kani::cover!(
        matches!(result, Err(IpcError::PayloadTooLarge { .. })),
        "oversize"
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_harness_ipc_reserved_nonzero_before_payload_len() {
    let bytes: [u8; IPC_HEADER_LEN] = kani::any();
    let [
        a,
        b,
        c,
        d,
        e,
        f,
        _,
        _,
        _,
        _,
        g,
        h,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        i,
        j,
        k,
        l,
    ] = bytes;
    kani::assume(u32::from_le_bytes([a, b, c, d]) == IPC_MAGIC);
    kani::assume(u16::from_le_bytes([e, f]) == IPC_VERSION);
    let reserved = u16::from_le_bytes([g, h]);
    kani::assume(reserved != 0);
    let limit = MaxPayloadBytes::DEFAULT;
    let result = IpcFrameHeader::decode(&bytes, limit);
    kani::assert(
        result == Err(IpcError::ReservedNonZero { actual: reserved }),
        "reserved error takes priority",
    );
    kani::cover!(
        usize::try_from(u32::from_le_bytes([i, j, k, l])).is_ok_and(|n| n > limit.get()),
        "both fields invalid"
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_harness_ipc_magic_before_version() {
    let bytes: [u8; IPC_HEADER_LEN] = kani::any();
    let [a, b, c, d, e, f, ..] = bytes;
    let magic = u32::from_le_bytes([a, b, c, d]);
    let version = u16::from_le_bytes([e, f]);
    kani::assume(version != IPC_VERSION);
    let result = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT);
    let expected = if magic == IPC_MAGIC {
        IpcError::UnsupportedVersion { actual: version }
    } else {
        IpcError::InvalidMagic { actual: magic }
    };
    kani::assert(
        result == Err(expected),
        "magic error takes priority over version",
    );
    kani::cover!(magic != IPC_MAGIC, "both magic and version invalid");
    kani::cover!(magic == IPC_MAGIC, "only version invalid in prefix");
}
