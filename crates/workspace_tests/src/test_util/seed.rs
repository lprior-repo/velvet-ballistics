use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeededBytes<const N: usize> {
    pub bytes: [u8; N],
}

impl<const N: usize> SeededBytes<N> {
    pub fn new(seed: u64) -> Option<Self> {
        if N == 0 {
            return None;
        }
        let mut rng = StdRng::seed_from_u64(seed);
        let mut bytes = [0u8; N];
        rng.fill(bytes.as_mut_slice());
        Some(Self { bytes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_bytes_determinism() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let a = SeededBytes::<32>::new(42).ok_or("expected non-empty seeded bytes")?;
        let b = SeededBytes::<32>::new(42).ok_or("expected non-empty seeded bytes")?;
        crate::try_assert_eq!(a.bytes, b.bytes)?;
        Ok(())
    }

    #[test]
    fn seeded_bytes_different_seeds() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let a = SeededBytes::<32>::new(42).ok_or("expected non-empty seeded bytes")?;
        let b = SeededBytes::<32>::new(43).ok_or("expected non-empty seeded bytes")?;
        crate::try_assert_ne!(a.bytes, b.bytes)?;
        Ok(())
    }

    #[test]
    fn seeded_bytes_zero_capacity() {
        let result = SeededBytes::<0>::new(42);
        assert!(result.is_none());
    }
}
