use super::CheckpointTransportError as Error;
use crate::value_store::value_bounds;

pub struct CheckpointWireCursor<'a> {
    remaining: &'a [u8],
}

impl<'a> CheckpointWireCursor<'a> {
    #[must_use]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { remaining: bytes }
    }

    #[must_use]
    pub const fn remaining(&self) -> &'a [u8] {
        self.remaining
    }

    pub fn take(&mut self, count: usize) -> Result<&'a [u8], Error> {
        let value = self
            .remaining
            .get(..count)
            .ok_or(Error::Malformed("truncated"))?;
        self.remaining = self
            .remaining
            .get(count..)
            .ok_or(Error::Malformed("truncated"))?;
        Ok(value)
    }

    pub fn unsigned(&mut self, bits: u32) -> Result<u64, Error> {
        if bits == 0 || bits > 64 {
            return Err(Error::InvalidLimit);
        }
        let mut value = 0_u64;
        for index in 0_u32..10 {
            let byte = *self.take(1)?.first().ok_or(Error::Malformed("integer"))?;
            let shift = index.checked_mul(7).ok_or(Error::Overflow)?;
            let payload = u64::from(byte & 127);
            let shifted = payload.checked_shl(shift).ok_or(Error::Overflow)?;
            if shift >= bits || (shift == 63 && payload > 1) {
                return Err(Error::Malformed("integer_overflow"));
            }
            value |= shifted;
            if byte & 128 == 0 {
                if index > 0 && payload == 0 {
                    return Err(Error::Malformed("noncanonical_integer"));
                }
                if bits < 64 && value >= 1_u64.checked_shl(bits).ok_or(Error::Overflow)? {
                    return Err(Error::Malformed("integer_width"));
                }
                return Ok(value);
            }
        }
        Err(Error::Malformed("integer_overflow"))
    }

    pub fn length(&mut self, limit: usize, field: &'static str) -> Result<usize, Error> {
        let count = usize::try_from(self.unsigned(64)?).map_err(|_| Error::Overflow)?;
        if !value_bounds::within(count, limit) {
            return Err(Error::Bound(field));
        }
        Ok(count)
    }

    pub fn matching(&mut self, bytes: &[u8]) -> Result<(), Error> {
        if self.take(bytes.len())? != bytes {
            return Err(Error::Malformed("authority_bytes"));
        }
        Ok(())
    }

    pub fn taint(&mut self) -> Result<(), Error> {
        if self.unsigned(32)? > 4 {
            return Err(Error::Malformed("taint"));
        }
        Ok(())
    }

    pub fn value(&mut self) -> Result<(), Error> {
        match self.unsigned(32)? {
            0 => Ok(()),
            1 => {
                if self.take(1)? > [1_u8].as_slice() {
                    return Err(Error::Malformed("bool"));
                }
                Ok(())
            }
            2 | 7 => self.unsigned(64).map(|_| ()),
            3 => {
                let bytes: [u8; 8] = self
                    .take(8)?
                    .try_into()
                    .map_err(|_| Error::Malformed("f64"))?;
                if !crate::value::finite_bits::accepted(u64::from_le_bytes(bytes)) {
                    return Err(Error::Malformed("f64"));
                }
                Ok(())
            }
            4..=6 => self.unsigned(32).map(|_| ()),
            _ => Err(Error::Malformed("slot_value")),
        }
    }
}

#[cfg(test)]
proptest::proptest! {
    #[test]
    fn checkpoint_tags_and_payload_consumption(tag: u8, n: i64, bits: u64) {
        let encoded = postcard::to_allocvec(&u32::from(tag))?;
        proptest::prop_assert_eq!(CheckpointWireCursor::new(&encoded).taint().is_ok(), tag < 5);
        let mut integer = postcard::to_allocvec(&crate::SlotValue::I64(n))?;
        integer.push(99);
        let mut cursor = CheckpointWireCursor::new(&integer);
        proptest::prop_assert!(cursor.value().is_ok());
        proptest::prop_assert_eq!(cursor.remaining(), &[99]);
        let mut float = vec![3];
        float.extend(bits.to_le_bytes());
        proptest::prop_assert_eq!(CheckpointWireCursor::new(&float).value().is_ok(), f64::from_bits(bits).is_finite());
        proptest::prop_assert_eq!(CheckpointWireCursor::new(&[1, tag]).value().is_ok(), tag < 2);
        proptest::prop_assert_eq!(CheckpointWireCursor::new(&encoded).value().is_ok(), tag == 0);
    }
}

#[cfg(test)]
proptest::proptest! {
    #[test]
    fn authority_prefix_consumption(bytes in proptest::collection::vec(0u8..=255, 1..128), suffix: u8) {
        let mut wire = bytes.clone();
        wire.push(suffix);
        let mut cursor = CheckpointWireCursor::new(&wire);
        proptest::prop_assert!(cursor.matching(&bytes).is_ok());
        proptest::prop_assert_eq!(cursor.remaining(), &[suffix]);
        let mut different = bytes.clone();
        if let Some(last) = different.last_mut() { *last ^= 1; }
        let mut mismatch = CheckpointWireCursor::new(&wire);
        proptest::prop_assert!(mismatch.matching(&different).is_err());
        proptest::prop_assert_eq!(mismatch.remaining(), &[suffix]);
        let mut short = CheckpointWireCursor::new(&bytes);
        proptest::prop_assert!(short.matching(&wire).is_err());
        proptest::prop_assert_eq!(short.remaining(), bytes.as_slice());
    }
}
