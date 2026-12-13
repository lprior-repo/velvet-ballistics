use serde::{Deserialize, Serialize};

pub(crate) const CLI_MAGIC: [u8; 4] = [0x56, 0x43, 0x4C, 0x41];

pub(crate) const MAX_PAYLOAD: usize = 64 * 1024;

pub(crate) const HEADER_SIZE: usize = 52;
pub(crate) const HEADER_SIZE_U32: u32 = 52;
pub(crate) const MAX_PAYLOAD_U32: u32 = 64 * 1024;
pub(crate) const CLI_SCHEMA_VERSION: u16 = 1;
pub(crate) const CLI_POSTCARD_KIND: u16 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CliPostcardContentType {
    JsonUtf8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CliPostcardPayload {
    pub(crate) schema_version: u16,
    pub(crate) kind: u16,
    pub(crate) content_type: CliPostcardContentType,
    pub(crate) json_utf8: Vec<u8>,
}

impl CliPostcardPayload {
    pub(crate) fn from_json_utf8(json_utf8: Vec<u8>) -> Result<Self, super::PostcardError> {
        if json_utf8.len() > MAX_PAYLOAD {
            return Err(super::PostcardError::PayloadTooLarge);
        }
        Ok(Self {
            schema_version: CLI_SCHEMA_VERSION,
            kind: CLI_POSTCARD_KIND,
            content_type: CliPostcardContentType::JsonUtf8,
            json_utf8,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PostcardHeader {
    pub(crate) magic: [u8; 4],
    pub(crate) schema_version: u16,
    pub(crate) kind: u16,
    pub(crate) header_len: u32,
    pub(crate) payload_len: u32,
    pub(crate) payload_digest: [u8; 32],
    pub(crate) header_crc: u32,
}

impl PostcardHeader {
    pub(crate) fn validate(&self) -> Result<(), super::PostcardError> {
        if self.magic != CLI_MAGIC {
            return Err(super::PostcardError::InvalidMagic);
        }
        if self.header_len != HEADER_SIZE_U32 {
            return Err(super::PostcardError::InvalidHeaderLength);
        }
        if self.payload_len > MAX_PAYLOAD_U32 {
            return Err(super::PostcardError::PayloadTooLarge);
        }
        Ok(())
    }

    pub(crate) fn from_bytes(data: &[u8]) -> Result<Self, super::PostcardError> {
        if data.len() < HEADER_SIZE {
            return Err(super::PostcardError::DecodeFailed);
        }

        let magic = super::read_array::<4>(data, 0)?;
        let schema_version = u16::from_le_bytes(super::read_array::<2>(data, 4)?);
        let kind = u16::from_le_bytes(super::read_array::<2>(data, 6)?);
        let header_len = u32::from_le_bytes(super::read_array::<4>(data, 8)?);
        let payload_len = u32::from_le_bytes(super::read_array::<4>(data, 12)?);
        let payload_digest = super::read_array::<32>(data, 16)?;
        let header_crc = u32::from_le_bytes(super::read_array::<4>(data, 48)?);

        Ok(PostcardHeader {
            magic,
            schema_version,
            kind,
            header_len,
            payload_len,
            payload_digest,
            header_crc,
        })
    }
}
