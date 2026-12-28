const CALLS: [&str; 1] = ["envelope::body_end"];

#[path = "crates/vb_runtime/src/recovery/image.rs"]
mod image {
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

}

