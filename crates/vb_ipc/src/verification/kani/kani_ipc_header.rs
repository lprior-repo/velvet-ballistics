#![forbid(unsafe_code)]

use crate::{
    IPC_HEADER_LEN, IPC_MAGIC, IPC_VERSION, IpcCommand, IpcError, IpcFrameHeader, MaxPayloadBytes,
};

#[kani::proof]
fn kani_ipc_header_decode_valid() {
    let command = IpcCommand::Health;
    let flags: u16 = 0;
    let correlation: u64 = 12345;
    let payload_len: u32 = 0;

    let header = IpcFrameHeader::new(command, flags, correlation, payload_len);
    let encoded = header.encode();
    kani::assert(encoded.is_ok(), "a fixed-size header must encode");
    let Ok(encoded) = encoded else { return };

    let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT);
    kani::assert(decoded.is_ok(), "valid header decodes successfully");

    if let Ok(h) = decoded {
        kani::assert(h.command == command, "decoded command is preserved");
        kani::assert(h.flags == flags, "decoded flags are preserved");
        kani::assert(
            h.correlation == correlation,
            "decoded correlation is preserved",
        );
        kani::assert(
            h.payload_len == payload_len,
            "decoded payload length is preserved",
        );
    }
}

#[kani::proof]
fn kani_ipc_header_rejects_bad_magic() {
    let mut bytes = [0u8; IPC_HEADER_LEN];
    let raw: u32 = kani::any();
    let invalid = if raw == IPC_MAGIC { raw ^ 1 } else { raw };
    bytes[0..4].copy_from_slice(&invalid.to_le_bytes());
    bytes[4..6].copy_from_slice(&IPC_VERSION.to_le_bytes());
    bytes[6..8].copy_from_slice(&IpcCommand::Health.as_u16().to_le_bytes());

    let decoded = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT);
    kani::assert(
        matches!(decoded, Err(IpcError::InvalidMagic { actual }) if actual == invalid),
        "invalid magic should return error",
    );
}

#[kani::proof]
fn kani_ipc_header_rejects_bad_version() {
    let mut bytes = [0u8; IPC_HEADER_LEN];
    bytes[0..4].copy_from_slice(&IPC_MAGIC.to_le_bytes());
    let raw: u16 = kani::any();
    let invalid = if raw == IPC_VERSION { raw ^ 1 } else { raw };
    bytes[4..6].copy_from_slice(&invalid.to_le_bytes());
    bytes[6..8].copy_from_slice(&IpcCommand::Health.as_u16().to_le_bytes());

    let decoded = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT);
    kani::assert(
        matches!(decoded, Err(IpcError::UnsupportedVersion { actual }) if actual == invalid),
        "unsupported version should return error",
    );
}

#[kani::proof]
fn kani_ipc_header_rejects_reserved_nonzero() {
    let mut bytes = [0u8; IPC_HEADER_LEN];
    bytes[0..4].copy_from_slice(&IPC_MAGIC.to_le_bytes());
    bytes[4..6].copy_from_slice(&IPC_VERSION.to_le_bytes());
    bytes[6..8].copy_from_slice(&IpcCommand::Health.as_u16().to_le_bytes());
    let raw: u16 = kani::any();
    let invalid = if raw == 0 { raw ^ 1 } else { raw };
    bytes[10..12].copy_from_slice(&invalid.to_le_bytes());

    let decoded = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT);
    kani::assert(
        matches!(decoded, Err(IpcError::ReservedNonZero { actual }) if actual == invalid),
        "non-zero reserved should return error",
    );
}

#[kani::proof]
// Five commands plus the final iterator exhaustion check.
#[kani::unwind(6)]
fn kani_ipc_header_decode_various_commands() {
    let commands: &[IpcCommand] = &[
        IpcCommand::Health,
        IpcCommand::Shutdown,
        IpcCommand::SubmitRun,
        IpcCommand::CancelRun,
        IpcCommand::InspectRun,
    ];

    for &command in commands {
        let header = IpcFrameHeader::new(command, 0, 0, 0);
        let encoded = header.encode();
        kani::assert(encoded.is_ok(), "a fixed-size header must encode");
        let Ok(encoded) = encoded else { return };

        let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT);
        kani::assert(decoded.is_ok(), "command decodes successfully");
    }
}

#[kani::proof]
fn kani_ipc_header_preserves_all_fields() {
    let command = IpcCommand::SubmitRun;
    let flags = u16::from(kani::any::<u8>());
    let correlation: u64 = kani::any();
    let payload_len: u32 = 256;

    let header = IpcFrameHeader::new(command, flags, correlation, payload_len);
    let encoded = header.encode();
    kani::assert(encoded.is_ok(), "a fixed-size header must encode");
    let Ok(encoded) = encoded else { return };

    let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT);
    kani::assert(
        decoded.is_ok(),
        "valid flags and in-bound length must decode",
    );
    let Ok(decoded) = decoded else { return };

    kani::assert(decoded.command == command, "decoded command is preserved");
    kani::assert(decoded.flags == flags, "decoded flags are preserved");
    kani::assert(
        decoded.correlation == correlation,
        "decoded correlation is preserved",
    );
    kani::assert(
        decoded.payload_len == payload_len,
        "decoded payload length is preserved",
    );
}
