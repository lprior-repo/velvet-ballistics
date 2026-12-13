#![forbid(unsafe_code)]

use thiserror::Error;
use vb_core::DiagnosticCode;

use crate::commands::IpcCommand;

#[derive(Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum IpcError {
    #[error("memory ingress queue is full")]
    Full,
    #[error("memory ingress queue is disconnected")]
    Disconnected,
    #[error("ingress payload is too large: actual={actual}, limit={limit}")]
    PayloadTooLarge { actual: usize, limit: usize },
    #[error("invalid IPC frame magic: actual={actual:#010x}")]
    InvalidMagic { actual: u32 },
    #[error("unsupported IPC frame version: actual={actual}")]
    UnsupportedVersion { actual: u16 },
    #[error("unknown IPC command: {0}")]
    UnknownCommand(u16),
    #[error("invalid flags for IPC command {command:?}: flags={flags:#06x}")]
    InvalidCommandFlags { command: IpcCommand, flags: u16 },
    #[error(
        "reserved flag bits set for IPC command {command:?}: actual={actual:#06x}, reserved_mask={reserved_mask:#06x}"
    )]
    ReservedBitsSet {
        command: IpcCommand,
        actual: u16,
        reserved_mask: u16,
    },
    #[error("IPC reserved header field is non-zero: actual={actual}")]
    ReservedNonZero { actual: u16 },
    #[error("IPC payload length mismatch: header={header}, actual={actual}")]
    PayloadLengthMismatch { header: usize, actual: usize },
    #[error("failed to encode IPC header")]
    HeaderEncodeFailed,
    #[error("failed to decode IPC header")]
    HeaderDecodeFailed,
    #[error("IPC payload length cannot fit usize: actual={actual}")]
    PayloadLengthOutOfRange { actual: u32 },
    #[error("failed to encode IPC payload")]
    PayloadEncodeFailed,
    #[error("failed to decode IPC payload")]
    PayloadDecodeFailed,
    #[error("failed to decode IPC response")]
    ResponseDecodeFailed,
}

impl IpcError {
    pub const IPC_FRAME_INVALID_RUNTIME_CODE: &str = "IPC_FRAME_INVALID";
    pub const IPC_PAYLOAD_TOO_LARGE_RUNTIME_CODE: &str = "IPC_PAYLOAD_TOO_LARGE";
    pub const QUEUE_FULL_RUNTIME_CODE: &str = "QUEUE_FULL";

    pub const FULL_CODE: DiagnosticCode = DiagnosticCode::new(0x3001);
    pub const DISCONNECTED_CODE: DiagnosticCode = DiagnosticCode::new(0x3002);
    pub const PAYLOAD_TOO_LARGE_CODE: DiagnosticCode = DiagnosticCode::new(0x3003);
    pub const INVALID_MAGIC_CODE: DiagnosticCode = DiagnosticCode::new(0x3004);
    pub const UNSUPPORTED_VERSION_CODE: DiagnosticCode = DiagnosticCode::new(0x3005);
    pub const UNKNOWN_COMMAND_CODE: DiagnosticCode = DiagnosticCode::new(0x3006);
    pub const RESERVED_NON_ZERO_CODE: DiagnosticCode = DiagnosticCode::new(0x3007);
    pub const PAYLOAD_LENGTH_MISMATCH_CODE: DiagnosticCode = DiagnosticCode::new(0x3008);
    pub const HEADER_ENCODE_FAILED_CODE: DiagnosticCode = DiagnosticCode::new(0x3009);
    pub const HEADER_DECODE_FAILED_CODE: DiagnosticCode = DiagnosticCode::new(0x300A);
    pub const PAYLOAD_LENGTH_OUT_OF_RANGE_CODE: DiagnosticCode = DiagnosticCode::new(0x300B);
    pub const PAYLOAD_ENCODE_FAILED_CODE: DiagnosticCode = DiagnosticCode::new(0x300C);
    pub const PAYLOAD_DECODE_FAILED_CODE: DiagnosticCode = DiagnosticCode::new(0x300D);
    pub const RESPONSE_DECODE_FAILED_CODE: DiagnosticCode = DiagnosticCode::new(0x300E);
    pub const INVALID_COMMAND_FLAGS_CODE: DiagnosticCode = DiagnosticCode::new(0x3023);
    pub const RESERVED_BITS_SET_CODE: DiagnosticCode = DiagnosticCode::new(0x3024);

    #[must_use]
    pub const fn diagnostic_code(&self) -> DiagnosticCode {
        match self {
            Self::Full => Self::FULL_CODE,
            Self::Disconnected => Self::DISCONNECTED_CODE,
            Self::PayloadTooLarge { .. } => Self::PAYLOAD_TOO_LARGE_CODE,
            Self::InvalidMagic { .. } => Self::INVALID_MAGIC_CODE,
            Self::UnsupportedVersion { .. } => Self::UNSUPPORTED_VERSION_CODE,
            Self::UnknownCommand(_) => Self::UNKNOWN_COMMAND_CODE,
            Self::ReservedNonZero { .. } => Self::RESERVED_NON_ZERO_CODE,
            Self::PayloadLengthMismatch { .. } => Self::PAYLOAD_LENGTH_MISMATCH_CODE,
            Self::HeaderEncodeFailed => Self::HEADER_ENCODE_FAILED_CODE,
            Self::HeaderDecodeFailed => Self::HEADER_DECODE_FAILED_CODE,
            Self::PayloadLengthOutOfRange { .. } => Self::PAYLOAD_LENGTH_OUT_OF_RANGE_CODE,
            Self::PayloadEncodeFailed => Self::PAYLOAD_ENCODE_FAILED_CODE,
            Self::PayloadDecodeFailed => Self::PAYLOAD_DECODE_FAILED_CODE,
            Self::ResponseDecodeFailed => Self::RESPONSE_DECODE_FAILED_CODE,
            Self::InvalidCommandFlags { .. } => Self::INVALID_COMMAND_FLAGS_CODE,
            Self::ReservedBitsSet { .. } => Self::RESERVED_BITS_SET_CODE,
        }
    }

    #[must_use]
    pub const fn runtime_code(&self) -> Option<&'static str> {
        match self {
            Self::Full => Some(Self::QUEUE_FULL_RUNTIME_CODE),
            Self::PayloadTooLarge { .. } | Self::PayloadLengthOutOfRange { .. } => {
                Some(Self::IPC_PAYLOAD_TOO_LARGE_RUNTIME_CODE)
            }
            Self::InvalidMagic { .. }
            | Self::UnsupportedVersion { .. }
            | Self::UnknownCommand(_)
            | Self::InvalidCommandFlags { .. }
            | Self::ReservedBitsSet { .. }
            | Self::ReservedNonZero { .. }
            | Self::PayloadLengthMismatch { .. }
            | Self::HeaderDecodeFailed
            | Self::PayloadDecodeFailed
            | Self::ResponseDecodeFailed => Some(Self::IPC_FRAME_INVALID_RUNTIME_CODE),
            Self::Disconnected | Self::HeaderEncodeFailed | Self::PayloadEncodeFailed => None,
        }
    }
}

pub(crate) fn u32_to_usize(value: u32) -> Result<usize, IpcError> {
    match usize::try_from(value) {
        Ok(converted) => Ok(converted),
        Err(_) => Err(IpcError::PayloadLengthOutOfRange { actual: value }),
    }
}
