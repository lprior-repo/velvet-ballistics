#![forbid(unsafe_code)]

use crate::errors::{CoreError, CoreResult};
use core::fmt;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
#[repr(transparent)]
pub struct FiniteF64(f64);

impl Eq for FiniteF64 {}

impl fmt::Display for FiniteF64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FiniteF64 {
    pub fn new(value: f64) -> CoreResult<Self> {
        if super::finite_bits::accepted(value.to_bits()) {
            Ok(Self(value))
        } else {
            Err(CoreError::NonFiniteNumber)
        }
    }

    #[must_use]
    pub fn from_i64(value: i64) -> Self {
        let [a, b, c, d, e, f, g, h] = value.to_be_bytes();
        let high = i32::from_be_bytes([a, b, c, d]);
        let low = u32::from_be_bytes([e, f, g, h]);
        Self(f64::from(high) * 4_294_967_296.0 + f64::from(low))
    }

    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }

    #[cfg(kani)]
    pub(crate) fn _kani_any() -> Self {
        let value: f64 = kani::any();
        kani::assume(value.is_finite());
        Self(value)
    }
}

impl Serialize for FiniteF64 {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_f64(self.0)
    }
}

impl<'de> Deserialize<'de> for FiniteF64 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        f64::deserialize(deserializer).and_then(|value| {
            Self::new(value).map_err(|err| serde::de::Error::custom(err.to_string()))
        })
    }
}

#[cfg(test)]
proptest::proptest! {
    #[test]
    fn finite_wire_preserves_bits(bits: u64) {
        for raw in [bits, 0, 1_u64 << 63, f64::INFINITY.to_bits(), f64::NAN.to_bits()] {
            let finite = f64::from_bits(raw).is_finite();
            let bytes = raw.to_le_bytes();
            let decoded = postcard::from_bytes::<FiniteF64>(&bytes);
            proptest::prop_assert_eq!(decoded.is_ok(), finite);
            let result = FiniteF64::new(f64::from_bits(raw));
            proptest::prop_assert_eq!(result.is_ok(), finite);
            if finite {
                proptest::prop_assert_eq!(decoded?.get().to_bits(), raw);
                proptest::prop_assert_eq!(postcard::to_allocvec(&result?)?, bytes);
            }
        }
    }
}
