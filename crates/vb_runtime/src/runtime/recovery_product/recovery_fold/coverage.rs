use super::{ImageRefusal, RunImage};

/// Check the covered journal first, then agreement among the stored readers.
pub(super) fn validate(image: &RunImage, covered_digest: [u8; 32]) -> Result<(), ImageRefusal> {
    if image.covers().rows_digest != covered_digest {
        return Err(ImageRefusal::Digest);
    }
    if image.last != image.rows.counts().summary().last_seq
        || image.last.get() != image.replay.last_seq()
        || image.last != image.head.read.last().ok_or(ImageRefusal::Plan)?
        || image.run != image.replay.run()
        || image.run != image.rows.counts().summary().run
    {
        return Err(ImageRefusal::Body {
            part: "inconsistent",
        });
    }
    Ok(())
}
