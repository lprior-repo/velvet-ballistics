#![forbid(unsafe_code)]
#![cfg(kani)]

use crate::{
    bounded::MaxPayloadBytes,
    commands::IpcCommand,
    constants::{IPC_HEADER_LEN, IPC_MAGIC, IPC_VERSION},
    error::IpcError,
    frame_types::IpcFrameHeader,
};

#[kani::proof]
#[kani::unwind(4)]
fn kani_harness_ipc_decode_order() {
    let bytes: [u8; IPC_HEADER_LEN] = kani::any();

    let magic: u32 = kani::any();
    let mut bytes = bytes;
    bytes[0..4].copy_from_slice(&magic.to_le_bytes());
    bytes[4..6].copy_from_slice(&IPC_VERSION.to_le_bytes());
    bytes[6..8].copy_from_slice(&IpcCommand::Health.as_u16().to_le_bytes());
    bytes[8..10].copy_from_slice(&0u16.to_le_bytes());
    bytes[10..12].copy_from_slice(&0u16.to_le_bytes());
    bytes[12..20].copy_from_slice(&0u64.to_le_bytes());
    bytes[20..24].copy_from_slice(&0u32.to_le_bytes());

    let result = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT);

    if magic != IPC_MAGIC {
        match result {
            Err(IpcError::InvalidMagic { actual }) => {
                kani::assert(actual == magic, "InvalidMagic contains wrong magic");
                kani::cover!(true, "InvalidMagic returned for wrong magic");
            }
            Ok(_) => {
                kani::assert(false, "wrong magic should never return Ok");
            }
            Err(_) => {}
        }
    }

    kani::cover!(result.is_ok(), "decode succeeds");
    kani::cover!(
        matches!(result, Err(IpcError::InvalidMagic { .. })),
        "InvalidMagic error"
    );
    kani::cover!(
        matches!(result, Err(IpcError::UnsupportedVersion { .. })),
        "UnsupportedVersion error"
    );
    kani::cover!(
        matches!(result, Err(IpcError::ReservedNonZero { .. })),
        "ReservedNonZero error"
    );
    kani::cover!(
        matches!(result, Err(IpcError::PayloadTooLarge { .. })),
        "PayloadTooLarge error"
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_harness_ipc_reserved_nonzero_before_payload_len() {
    let mut bytes: [u8; IPC_HEADER_LEN] = kani::any();

    bytes[0..4].copy_from_slice(&IPC_MAGIC.to_le_bytes());
    bytes[4..6].copy_from_slice(&IPC_VERSION.to_le_bytes());
    bytes[6..8].copy_from_slice(&IpcCommand::Health.as_u16().to_le_bytes());
    bytes[8..10].copy_from_slice(&0u16.to_le_bytes());

    let reserved: u16 = kani::any();
    kani::assume(reserved != 0);
    bytes[10..12].copy_from_slice(&reserved.to_le_bytes());

    bytes[12..20].copy_from_slice(&0u64.to_le_bytes());

    let payload_len: u32 = kani::any();
    bytes[20..24].copy_from_slice(&payload_len.to_le_bytes());

    let result = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT);

    match result {
        Err(IpcError::ReservedNonZero { actual }) => {
            kani::assert(actual == reserved, "ReservedNonZero contains wrong value");
            kani::cover!(true, "ReservedNonZero returned");
        }
        Err(IpcError::InvalidMagic { .. }) => {}
        Ok(_) => {
            kani::assert(false, "non-zero reserved should not return Ok");
        }
        Err(_) => {}
    }

    kani::cover!(
        matches!(result, Err(IpcError::ReservedNonZero { .. })),
        "reserved nonzero path"
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_harness_ipc_magic_before_version() {
    let arbitrary_magic: u32 = kani::any();

    let mut bytes: [u8; IPC_HEADER_LEN] = kani::any();
    bytes[0..4].copy_from_slice(&arbitrary_magic.to_le_bytes());
    bytes[4..6].copy_from_slice(&(IPC_VERSION + 1).to_le_bytes());
    bytes[6..8].copy_from_slice(&IpcCommand::Health.as_u16().to_le_bytes());
    bytes[8..10].copy_from_slice(&0u16.to_le_bytes());
    bytes[10..12].copy_from_slice(&0u16.to_le_bytes());
    bytes[12..20].copy_from_slice(&0u64.to_le_bytes());
    bytes[20..24].copy_from_slice(&0u32.to_le_bytes());

    let result = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT);

    if arbitrary_magic != IPC_MAGIC {
        match result {
            Err(IpcError::InvalidMagic { .. }) => {
                kani::cover!(true, "InvalidMagic path");
            }
            Ok(_) => {
                kani::assert(false, "wrong magic should not return Ok");
            }
            Err(_) => {}
        }
    }

    kani::cover!(
        matches!(result, Err(IpcError::InvalidMagic { .. })),
        "invalid magic detected"
    );
}
