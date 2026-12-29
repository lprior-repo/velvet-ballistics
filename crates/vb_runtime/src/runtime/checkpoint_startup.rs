use super::{PolicyAuthority, RunImage, Runtime, run_image::RowsDigest};
use crate::RuntimeResult;
use crate::recovery::{RuntimeRecoveryProduct as Product, image::ImageRefusal};
use vb_core::RunId;
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

#[path = "checkpoint_startup/choice.rs"]
mod choice;
#[path = "checkpoint_startup/fit.rs"]
mod fit;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckpointStartup {
    #[default]
    Off,
    Shadow {
        max_bytes: usize,
    },
    On {
        max_bytes: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckpointRejection {
    Storage,
    Missing,
    Image(ImageRefusal),
    OutsideJournal,
    PrefixMismatch,
    Replay,
    NotResumable,
    Install,
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct CheckpointReport {
    pub selected: Option<EventSeq>,
    pub shadow_match: Option<bool>,
    pub rejected: Vec<CheckpointRejection>,
}

use CheckpointRejection as Reject;

// Fjall returns the retained keys oldest first. Hash each covered row once,
// saving a digest at each cut before trying the candidates newest first.
fn cuts(
    rows: &[JournalEvent],
    entries: Vec<(EventSeq, Vec<u8>)>,
) -> Vec<(EventSeq, Vec<u8>, Option<RowsDigest>)> {
    let mut digest = RowsDigest::default();
    let mut unread = rows.iter();
    let mut valid = true;
    entries
        .into_iter()
        .map(|(key, bytes)| {
            let cut = key
                .get()
                .checked_add(1)
                .and_then(|n| usize::try_from(n).ok());
            let snapshot = cut.filter(|&n| n <= rows.len()).and_then(|n| {
                let consumed = rows.len().checked_sub(unread.len())?;
                for row in unread.by_ref().take(n.checked_sub(consumed)?) {
                    valid = valid && digest.push(row).is_ok();
                }
                valid.then_some(digest)
            });
            (key, bytes, snapshot)
        })
        .collect()
}

impl Runtime {
    fn checked_candidate(
        &self,
        run: RunId,
        rows: &[JournalEvent],
        key: EventSeq,
        bytes: &[u8],
        digest: Option<RowsDigest>,
        max_bytes: usize,
    ) -> Result<Product, Reject> {
        if bytes.len() > max_bytes {
            return Err(Reject::Image(ImageRefusal::TooLarge));
        }
        let image = RunImage::load(bytes).map_err(Reject::Image)?;
        let covered = image.covers();
        let index = usize::try_from(key.get()).map_err(|_| Reject::OutsideJournal)?;
        let last = rows.get(index).ok_or(Reject::OutsideJournal)?;
        if !fit::fits(
            covered.run == run,
            key.get(),
            covered.last.get(),
            last.seq().get(),
            digest == Some(image.digest),
        ) {
            return Err(Reject::PrefixMismatch);
        }
        self.replay_candidate(run, rows, index, image, covered.rows_digest)
    }

    fn replay_candidate(
        &self,
        run: RunId,
        rows: &[JournalEvent],
        index: usize,
        image: RunImage,
        covered_digest: [u8; 32],
    ) -> Result<Product, Reject> {
        let cut = fit::boundary(index, rows.len()).ok_or(Reject::OutsideJournal)?;
        let (head, tail) = rows.split_at_checked(cut).ok_or(Reject::OutsideJournal)?;
        let product = self
            .recover_product_from_image(run, image, head, covered_digest, tail)
            .map_err(|_| Reject::Replay)?;
        match product {
            Product::Resumable(_) => Ok(product),
            _ => Err(Reject::NotResumable),
        }
    }

    fn select_checkpoint(
        &self,
        journal: &FjallJournal,
        run: RunId,
        rows: &[JournalEvent],
        max_bytes: usize,
        report: &mut CheckpointReport,
    ) -> Option<Product> {
        let Ok(entries) = journal.checkpoints(run) else {
            report.rejected.push(Reject::Storage);
            return None;
        };
        if entries.is_empty() {
            report.rejected.push(Reject::Missing);
        }
        for (key, bytes, digest) in cuts(rows, entries).into_iter().rev() {
            match self.checked_candidate(run, rows, key, &bytes, digest, max_bytes) {
                Ok(product) => {
                    report.selected = Some(key);
                    return Some(product);
                }
                Err(reason) => report.rejected.push(reason),
            }
        }
        None
    }

    pub fn recover_stored_product_with_checkpoint(
        &self,
        run: RunId,
        mode: CheckpointStartup,
        report: &mut CheckpointReport,
    ) -> RuntimeResult<Product> {
        *report = CheckpointReport::default();
        let max_bytes = match mode {
            CheckpointStartup::Off => {
                return self.recover_product_under(run, PolicyAuthority::Admission);
            }
            CheckpointStartup::On { max_bytes } | CheckpointStartup::Shadow { max_bytes } => {
                max_bytes
            }
        };
        let journal = self.recovery_storage_journal()?;
        let rows = Self::load_recovery_events(journal.as_ref(), run)?;
        let candidate = self.select_checkpoint(&journal, run, &rows, max_bytes, report);
        let shadow = matches!(mode, CheckpointStartup::Shadow { .. });
        if choice::use_image(mode != CheckpointStartup::Off, shadow, candidate.is_some()) {
            if let Some(product) = candidate {
                return Ok(product);
            }
        }
        let full = self.recover_product_from(run, rows, journal, PolicyAuthority::Admission);
        report.shadow_match =
            candidate.map(|image| full.as_ref().is_ok_and(|reference| reference == &image));
        full
    }

    pub fn recover_stored_run_with_checkpoint(
        &mut self,
        run: RunId,
        mode: CheckpointStartup,
        report: &mut CheckpointReport,
    ) -> RuntimeResult<()> {
        *report = CheckpointReport::default();
        if self.shard_for(run)?.knows_run(run) {
            return Err(crate::RuntimeError::RunAlreadyExists);
        }
        let product = self.recover_stored_product_with_checkpoint(run, mode, report)?;
        let attempt = self.install_stored_product(run, product);
        if choice::retry_full(
            matches!(mode, CheckpointStartup::On { .. }),
            report.selected.is_some(),
            matches!(attempt, Ok(Err(_))),
            attempt.is_ok(),
        ) {
            report.rejected.push(CheckpointRejection::Install);
            report.selected = None;
            let full = self.recover_product_under(run, PolicyAuthority::Admission)?;
            return self.install_stored_product(run, full)?;
        }
        attempt?
    }

    // Only a clean refusal can be retried. A cleanup failure must propagate
    // immediately rather than installing a second command over partial state.
    fn install_stored_product(
        &mut self,
        run: RunId,
        product: crate::recovery::RuntimeRecoveryProduct,
    ) -> RuntimeResult<RuntimeResult<()>> {
        let crate::recovery::RuntimeRecoveryProduct::Resumable(product) = product else {
            return Ok(Err(Self::rejected_recovery_product_error(product)));
        };
        let command = match self.recover_command(*product, PolicyAuthority::Admission) {
            Ok(command) => command,
            Err(error) => return Ok(Err(error)),
        };
        let shard = self.shard_for_mut(run)?;
        let recovered = shard.handle_recover(command);
        if recovered.is_err() {
            shard.forget_refused_run(run)?;
        }
        Ok(recovered)
    }
}
