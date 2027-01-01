//! Independent D7 arithmetic replay for the empty-invariant affine1 profile.
//! Only the host generator can reconstruct the trusted VGO1 obligations.
#![forbid(unsafe_code)]
use super::proof::proves;

#[cfg(test)]
mod tests;

type Checked<T> = Result<T, &'static str>;
const BAD: &str = "E_EVIDENCE";
const LIMIT: &str = "E_LIMIT";
const SYMBOLIC: &[u8] = b"\x07\x00\x00\x00\x08symbolic";
const AFFINE: &[u8] = b"\x07\x00\x00\x00\x07affine1";

/// Replay one canonical certificate against all trusted VGO1 goals, in order.
///
/// The caller must derive the goals from the pinned program and manifest.
/// Never accept them from the proof author. This validates arithmetic only.
///
/// # Errors
/// Rejects malformed framing, excessive sizes, noncanonical ordering, unsupported
/// invariants, missing or trailing data, and any failed affine implication.
pub fn verify(wire: &[u8], goals: &[u8]) -> Result<(), &'static str> {
    if wire.len() > 16_777_216 || goals.len() > 268_435_456 {
        return Err(LIMIT);
    }
    let mut proof = Reader(wire);
    let mut trusted = Reader(goals);
    let count = header(&mut proof, &mut trusted)?;
    for index in 0..count {
        verify_one(&mut proof, &mut trusted, index)?;
    }
    if !proof.0.is_empty() || !trusted.0.is_empty() {
        return Err(BAD);
    }
    Ok(())
}

fn header(proof: &mut Reader<'_>, trusted: &mut Reader<'_>) -> Checked<u32> {
    trusted.expect(b"VGO1")?;
    let count = u32::from_be_bytes(trusted.take()?);
    if count > 65_536 {
        return Err(LIMIT);
    }
    proof.list(4)?;
    proof.expect(SYMBOLIC)?;
    proof.expect(AFFINE)?;
    proof.list(0)?;
    proof.list(count)?;
    let n = usize::try_from(count).map_err(|_| LIMIT)?;
    // The smallest proof has a list header, two naturals and an empty list.
    // A constant goal without premises takes four framing bytes and one i64.
    proof.require(n, 28)?;
    trusted.require(n, 12)?;
    Ok(count)
}

fn verify_one(proof: &mut Reader<'_>, trusted: &mut Reader<'_>, index: u32) -> Checked<()> {
    proof.list(3)?;
    if proof.natural()? != index {
        return Err(BAD);
    }
    let scale = proof.natural()?;
    let width = usize::from(u16::from_be_bytes(trusted.take()?));
    let count = usize::from(u16::from_be_bytes(trusted.take()?));
    if !(1..=65).contains(&width) || count > 256 {
        return Err(LIMIT);
    }
    trusted.require(
        count.checked_add(1).ok_or(LIMIT)?,
        width.checked_mul(8).ok_or(LIMIT)?,
    )?;
    let goal = trusted.row(width)?;
    let premises = trusted.premises(count, width)?;
    let weights = proof.weights(count)?;
    proves(&goal, &premises, scale, &weights)
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn expect(&mut self, prefix: &[u8]) -> Checked<()> {
        self.0 = self.0.strip_prefix(prefix).ok_or(BAD)?;
        Ok(())
    }

    fn take<const N: usize>(&mut self) -> Checked<[u8; N]> {
        let (bytes, rest) = self.0.split_first_chunk::<N>().ok_or(BAD)?;
        self.0 = rest;
        Ok(*bytes)
    }

    fn require(&self, count: usize, size: usize) -> Checked<()> {
        if count.checked_mul(size).ok_or(LIMIT)? > self.0.len() {
            return Err(BAD);
        }
        Ok(())
    }

    fn list_len(&mut self) -> Checked<u32> {
        self.expect(&[0x09])?;
        Ok(u32::from_be_bytes(self.take()?))
    }

    fn list(&mut self, expected: u32) -> Checked<()> {
        if self.list_len()? != expected {
            return Err(BAD);
        }
        Ok(())
    }

    fn natural(&mut self) -> Checked<u32> {
        self.expect(&[0x11])?;
        u32::try_from(u64::from_be_bytes(self.take()?)).map_err(|_| BAD)
    }

    fn row(&mut self, width: usize) -> Checked<Vec<i64>> {
        (0..width)
            .map(|_| self.take().map(i64::from_be_bytes))
            .collect()
    }

    fn premises(&mut self, count: usize, width: usize) -> Checked<Vec<Vec<i64>>> {
        let mut rows = Vec::with_capacity(count);
        for _ in 0..count {
            let row = self.row(width)?;
            if rows.last().is_some_and(|last| last >= &row) {
                return Err(BAD);
            }
            rows.push(row);
        }
        Ok(rows)
    }

    fn weights(&mut self, premises: usize) -> Checked<Vec<(u32, u32)>> {
        let count = usize::try_from(self.list_len()?).map_err(|_| LIMIT)?;
        if count > premises {
            return Err(BAD);
        }
        self.require(count, 23)?;
        let mut pairs = Vec::with_capacity(count);
        for _ in 0..count {
            self.list(2)?;
            pairs.push((self.natural()?, self.natural()?));
        }
        Ok(pairs)
    }
}
