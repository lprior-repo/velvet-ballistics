#![forbid(unsafe_code)]
//! IPC frame encoding and decoding utilities.

use byteorder::{LittleEndian, ReadBytesExt};
use std::io::{Cursor, Read, Write};

use crate::{IPC_HEADER_LEN, IPC_MAGIC, IpcCommand, IpcError, IpcFrameHeader, MaxPayloadBytes};

/// Maximum chunk size read per iteration when streaming a frame payload.
///
/// Bounds per-read stack usage and prevents a peer from forcing a large
/// upfront heap allocation by advertising a large `payload_len` before
/// sending any payload bytes.
const PAYLOAD_READ_CHUNK_BYTES: usize = 4096;

/// Encodes a complete IPC frame (header + payload) into a byte vector.
pub fn encode_frame(
    command: IpcCommand,
    flags: u16,
    correlation: u64,
    payload: &[u8],
) -> Result<Vec<u8>, IpcError> {
    let header = IpcFrameHeader::new(command, flags, correlation, payload_len_u32(payload.len())?);
    let header_bytes = header.encode()?;
    let total_len = IPC_HEADER_LEN
        .checked_add(payload.len())
        .ok_or(IpcError::PayloadTooLarge {
            actual: payload.len(),
            limit: usize::MAX,
        })?;
    let mut frame = Vec::new();
    frame
        .try_reserve_exact(total_len)
        .map_err(|_| IpcError::PayloadTooLarge {
            actual: payload.len(),
            limit: usize::MAX,
        })?;
    frame.extend_from_slice(&header_bytes);
    frame.extend_from_slice(payload);
    Ok(frame)
}

/// Decodes only the fixed header from a byte slice.
pub fn decode_frame_header(bytes: &[u8; IPC_HEADER_LEN]) -> Result<IpcFrameHeader, IpcError> {
    IpcFrameHeader::decode(bytes, MaxPayloadBytes::DEFAULT)
}

/// Decodes the payload from postcard bytes after the header has been validated,
/// rejecting any trailing bytes beyond the decoded payload.
pub fn decode_frame_payload(
    header: &IpcFrameHeader,
    payload: &[u8],
) -> Result<crate::IpcPayload, IpcError> {
    let Ok(expected_len) = usize::try_from(header.payload_len) else {
        return Err(IpcError::PayloadLengthOutOfRange {
            actual: header.payload_len,
        });
    };
    if payload.len() != expected_len {
        return Err(IpcError::PayloadLengthMismatch {
            header: expected_len,
            actual: payload.len(),
        });
    }
    let (decoded, remainder) =
        postcard::take_from_bytes(payload).map_err(|_| IpcError::PayloadDecodeFailed)?;
    if !remainder.is_empty() {
        return Err(IpcError::PayloadDecodeFailed);
    }
    Ok(decoded)
}

/// Validates that the magic bytes are correct before any allocation occurs.
pub fn validate_frame_magic(bytes: &[u8]) -> Result<(), IpcError> {
    if bytes.len() < 4 {
        return Err(IpcError::HeaderDecodeFailed);
    }
    let mut cursor = Cursor::new(bytes);
    let magic = cursor
        .read_u32::<LittleEndian>()
        .map_err(|_| IpcError::HeaderDecodeFailed)?;
    if magic != IPC_MAGIC {
        return Err(IpcError::InvalidMagic { actual: magic });
    }
    Ok(())
}

/// Validates that the payload length does not exceed the maximum before reading.
pub fn validate_frame_bounds(
    header: &IpcFrameHeader,
    max_payload: MaxPayloadBytes,
) -> Result<(), IpcError> {
    let Ok(payload_len) = usize::try_from(header.payload_len) else {
        return Err(IpcError::PayloadLengthOutOfRange {
            actual: header.payload_len,
        });
    };
    if payload_len > max_payload.get() {
        return Err(IpcError::PayloadTooLarge {
            actual: payload_len,
            limit: max_payload.get(),
        });
    }
    Ok(())
}

/// Reads a frame header from a Read trait object.
pub fn read_frame_header<R: Read>(reader: &mut R) -> Result<IpcFrameHeader, IpcError> {
    let mut header_bytes = [0u8; IPC_HEADER_LEN];
    reader
        .read_exact(&mut header_bytes)
        .map_err(|_| IpcError::HeaderDecodeFailed)?;
    decode_frame_header(&header_bytes)
}

/// Reads a frame header and validates it against an explicit payload limit.
pub fn read_frame_header_bounded<R: Read>(
    reader: &mut R,
    max_payload: MaxPayloadBytes,
) -> Result<IpcFrameHeader, IpcError> {
    let mut header_bytes = [0u8; IPC_HEADER_LEN];
    reader
        .read_exact(&mut header_bytes)
        .map_err(|_| IpcError::HeaderDecodeFailed)?;
    IpcFrameHeader::decode(&header_bytes, max_payload)
}

/// Reads the payload bytes following a validated header from a Read trait object.
pub fn read_frame_payload<R: Read>(
    reader: &mut R,
    header: &IpcFrameHeader,
) -> Result<Vec<u8>, IpcError> {
    validate_frame_bounds(header, MaxPayloadBytes::DEFAULT)?;
    read_payload_bytes(reader, header)
}

/// Reads payload bytes after enforcing an explicit payload limit.
pub fn read_frame_payload_bounded<R: Read>(
    reader: &mut R,
    header: &IpcFrameHeader,
    max_payload: MaxPayloadBytes,
) -> Result<Vec<u8>, IpcError> {
    validate_frame_bounds(header, max_payload)?;
    read_payload_bytes(reader, header)
}

fn read_payload_bytes<R: Read>(
    reader: &mut R,
    header: &IpcFrameHeader,
) -> Result<Vec<u8>, IpcError> {
    let Ok(payload_len) = usize::try_from(header.payload_len) else {
        return Err(IpcError::PayloadLengthOutOfRange {
            actual: header.payload_len,
        });
    };
    let mut payload = Vec::new();
    if payload_len == 0 {
        return Ok(payload);
    }
    let mut scratch = [0u8; PAYLOAD_READ_CHUNK_BYTES];
    while payload.len() < payload_len {
        let remaining = payload_len.saturating_sub(payload.len());
        let to_read = remaining.min(PAYLOAD_READ_CHUNK_BYTES);
        let Some(buf) = scratch.get_mut(..to_read) else {
            return Err(IpcError::PayloadDecodeFailed);
        };
        match reader.read(buf) {
            Ok(0) => return Err(IpcError::PayloadDecodeFailed),
            Ok(bytes_read) => {
                let Some(chunk) = buf.get(..bytes_read) else {
                    return Err(IpcError::PayloadDecodeFailed);
                };
                payload
                    .try_reserve(chunk.len())
                    .map_err(|_| IpcError::PayloadDecodeFailed)?;
                payload.extend_from_slice(chunk);
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(IpcError::PayloadDecodeFailed),
        }
    }
    Ok(payload)
}

/// Writes a complete frame to a Write trait object.
pub fn write_frame<W: Write>(
    writer: &mut W,
    command: IpcCommand,
    flags: u16,
    correlation: u64,
    payload: &[u8],
) -> Result<(), IpcError> {
    let frame = encode_frame(command, flags, correlation, payload)?;
    writer
        .write_all(&frame)
        .map_err(|_| IpcError::HeaderEncodeFailed)?;
    Ok(())
}

fn payload_len_u32(len: usize) -> Result<u32, IpcError> {
    u32::try_from(len).map_err(|_| IpcError::PayloadTooLarge {
        actual: len,
        limit: usize::try_from(u32::MAX).unwrap_or(usize::MAX),
    })
}

#[cfg(test)]
#[path = "frame/tests.rs"]
mod tests;

#[cfg(test)]
mod trailing_bytes_tests {
    use super::*;
    use vb_core::RunId;

    #[test]
    fn decode_frame_payload_rejects_trailing_bytes_after_unit_variant() {
        let encoded = postcard::to_allocvec(&crate::IpcPayload::Health);
        assert!(encoded.is_ok(), "encoding Health should succeed");
        let Ok(mut bytes) = encoded else {
            return;
        };
        bytes.push(0x00);

        let payload_len = u32::try_from(bytes.len());
        assert!(payload_len.is_ok(), "payload length should fit in u32");
        let Ok(payload_len) = payload_len else {
            return;
        };
        let header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, payload_len);

        assert_eq!(
            decode_frame_payload(&header, &bytes),
            Err(IpcError::PayloadDecodeFailed)
        );
    }

    #[test]
    fn decode_frame_payload_rejects_trailing_bytes_after_struct_variant() {
        let payload = crate::IpcPayload::CancelRun {
            run_id: RunId::new(7),
        };
        let encoded = postcard::to_allocvec(&payload);
        assert!(encoded.is_ok(), "encoding CancelRun should succeed");
        let Ok(mut bytes) = encoded else {
            return;
        };
        bytes.extend_from_slice(&[0xDE, 0xAD]);

        let payload_len = u32::try_from(bytes.len());
        assert!(payload_len.is_ok(), "payload length should fit in u32");
        let Ok(payload_len) = payload_len else {
            return;
        };
        let header = IpcFrameHeader::new(IpcCommand::CancelRun, 0, 2, payload_len);

        assert_eq!(
            decode_frame_payload(&header, &bytes),
            Err(IpcError::PayloadDecodeFailed)
        );
    }
}
