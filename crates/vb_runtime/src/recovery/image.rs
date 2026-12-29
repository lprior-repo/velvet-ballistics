#![forbid(unsafe_code)]

//! The bytes of a stored recovery: `VBRI`, format, rules, length of the body, body, and a
//! BLAKE3 digest over all of it. An image only saves work. Whoever reads one and gets a
//! refusal replays the rows instead.

use vb_core::RunId;
use vb_storage::EventSeq;

#[path = "image/envelope.rs"]
mod envelope;
use envelope::{Head, Refusal};

const MAGIC: [u8; 4] = *b"VBRI";
const FORMAT: u16 = 1;
/// Raise this when the same rows are read or replayed to another state than before.
/// Version 3 replays retry limits and taint, and accounts for abandoned Together lanes.
pub const RULES_VERSION: u32 = 3;
/// Larger images are not written and not read.
pub const MAX_IMAGE_BYTES: usize = 1024 * 1024;

const HEAD_BYTES: usize = 14;
const DIGEST_BYTES: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ImageRefusal {
    #[error("stored recovery is too large")]
    TooLarge,
    #[error("not a stored recovery")]
    Foreign,
    #[error("stored recovery has another format")]
    Format,
    #[error("stored recovery follows other replay rules")]
    Rules,
    #[error("stored recovery is cut short or too long")]
    Length,
    #[error("stored recovery does not match its digest")]
    Digest,
    #[error("stored recovery cannot be read: {part}")]
    Body { part: &'static str },
    #[error("stored recovery was made for another workflow or admission")]
    Plan,
    #[error("stored recovery of {found:?} does not belong to {expected:?}")]
    Run { expected: RunId, found: RunId },
}

impl From<Refusal> for ImageRefusal {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::TooLarge => Self::TooLarge,
            Refusal::Format => Self::Format,
            Refusal::Rules => Self::Rules,
            Refusal::Length => Self::Length,
        }
    }
}

/// The rows that an image stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Covered {
    pub run: RunId,
    pub last: EventSeq,
    /// Chained over the encoded rows from the first to the last.
    pub rows_digest: [u8; 32],
}

/// Puts a body into an image.
pub fn seal(body: &[u8]) -> Result<Vec<u8>, ImageRefusal> {
    let length = u32::try_from(body.len()).map_err(|_| ImageRefusal::TooLarge)?;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&FORMAT.to_le_bytes());
    bytes.extend_from_slice(&RULES_VERSION.to_le_bytes());
    bytes.extend_from_slice(&length.to_le_bytes());
    bytes.extend_from_slice(body);
    let digest = blake3::hash(&bytes);
    bytes.extend_from_slice(digest.as_bytes());
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(ImageRefusal::TooLarge);
    }
    Ok(bytes)
}

/// The body of an image that this code wrote and nothing changed.
pub fn open(bytes: &[u8]) -> Result<&[u8], ImageRefusal> {
    let end = body_end(bytes)?;
    let (sealed, digest) = bytes.split_at_checked(end).ok_or(ImageRefusal::Length)?;
    if blake3::hash(sealed).as_bytes().as_slice() != digest {
        return Err(ImageRefusal::Digest);
    }
    sealed.get(HEAD_BYTES..).ok_or(ImageRefusal::Length)
}

fn body_end(bytes: &[u8]) -> Result<usize, ImageRefusal> {
    let mut rest = bytes;
    if take::<4>(&mut rest) != Some(MAGIC) {
        return Err(ImageRefusal::Foreign);
    }
    let found = head(&mut rest).ok_or(ImageRefusal::Length)?;
    let ours = Head {
        format: FORMAT,
        rules: RULES_VERSION,
        body: 0,
    };
    let end = envelope::body_end(
        found,
        ours,
        wide(bytes.len()),
        wide(MAX_IMAGE_BYTES),
        wide(HEAD_BYTES),
        wide(DIGEST_BYTES),
    )?;
    usize::try_from(end).map_err(|_| ImageRefusal::Length)
}

fn head(rest: &mut &[u8]) -> Option<Head> {
    Some(Head {
        format: u16::from_le_bytes(take(rest)?),
        rules: u32::from_le_bytes(take(rest)?),
        body: u64::from(u32::from_le_bytes(take(rest)?)),
    })
}

fn take<const N: usize>(rest: &mut &[u8]) -> Option<[u8; N]> {
    let (taken, behind) = rest.split_first_chunk::<N>()?;
    *rest = behind;
    Some(*taken)
}

fn wide(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}
