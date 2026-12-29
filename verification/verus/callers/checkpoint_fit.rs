const CALLS: [&str; 2] = ["fit::fits", "fit::boundary"];

#[path = "crates/vb_runtime/src/runtime/checkpoint_startup.rs"]
mod checkpoint_startup {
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
}
}
