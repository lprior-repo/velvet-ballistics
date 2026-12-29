use super::stored_rows::StoredRunRows;
use super::*;
use crate::recovery::BudgetOriginRows;
use crate::recovery::image::{self, Covered, ImageRefusal};
use crate::recovery::readers::RowReader;
use serde::{Deserialize, Serialize};
use vb_core::StepIdx;
use vb_storage::recovery::complete_scalar::ReplayImage;
use vb_storage::{EventSeq, JournalEvent};

/// The rows in front of the work of a run. They name what all others are judged against.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct HeadRows {
    pub(super) read: RowsRead,
    pub(super) admissions: AdmissionRows,
    pub(super) origin: BudgetOriginRows,
}

impl RowReader for HeadRows {
    fn push(&mut self, row: &JournalEvent) {
        self.read.push(row);
        self.admissions.push(row);
        self.origin.push(row);
    }
}

/// A digest over the rows so far. Two histories with the same one have the same rows, so an
/// image does not fit a journal that was put back and went on in another way.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct RowsDigest([u8; 32]);

impl RowsDigest {
    pub(super) fn push(&mut self, row: &JournalEvent) -> RuntimeResult<()> {
        let encoded = postcard::to_allocvec(row).map_err(|_| RuntimeError::EncodeFailed)?;
        let mut hasher = blake3::Hasher::new();
        hasher.update(&self.0);
        hasher.update(&encoded);
        self.0 = *hasher.finalize().as_bytes();
        Ok(())
    }
}

/// A recovery that stopped behind a row of its run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunImage {
    pub(super) run: RunId,
    pub(super) last: EventSeq,
    pub(super) digest: RowsDigest,
    pub(super) head: HeadRows,
    pub(super) rows: StoredRunRows,
    pub(super) replay: ReplayImage,
    /// The step whose collect writes the next rows bring.
    pub(super) collecting: Option<StepIdx>,
}

impl RunImage {
    /// The digest of a covered journal prefix.
    pub fn rows_digest(rows: &[JournalEvent]) -> RuntimeResult<[u8; 32]> {
        let mut digest = RowsDigest::default();
        for row in rows {
            digest.push(row)?;
        }
        Ok(digest.0)
    }

    #[must_use]
    pub const fn covers(&self) -> Covered {
        Covered {
            run: self.run,
            last: self.last,
            rows_digest: self.digest.0,
        }
    }

    pub fn store(&self) -> Result<Vec<u8>, ImageRefusal> {
        let body = postcard::to_allocvec(self).map_err(|_| ImageRefusal::Body { part: "body" })?;
        image::seal(&body)
    }

    pub fn load(bytes: &[u8]) -> Result<Self, ImageRefusal> {
        match postcard::take_from_bytes(image::open(bytes)?) {
            Ok((read, [])) => Ok(read),
            _ => Err(ImageRefusal::Body { part: "body" }),
        }
    }
}

