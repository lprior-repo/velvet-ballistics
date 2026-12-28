#![forbid(unsafe_code)]

use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[cfg(test)]
mod mutation_cases_tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Bound {
    pub min: Option<i64>,
    pub max: Option<i64>,
}

impl Bound {
    pub const UNBOUNDED: Self = Self {
        min: None,
        max: None,
    };

    #[must_use]
    pub const fn new(min: Option<i64>, max: Option<i64>) -> Self {
        Self { min, max }
    }

    #[must_use]
    pub const fn lower(self) -> Option<i64> {
        self.min
    }

    #[must_use]
    pub const fn upper(self) -> Option<i64> {
        self.max
    }

    #[must_use]
    pub const fn contains(self, value: i64) -> bool {
        let (lower, upper) = self.endpoints();
        super::input_bounds::accepts(lower, upper, value)
    }

    // Missing bounds are the extrema of the representable input domain.
    const fn endpoints(self) -> (i64, i64) {
        let lower = match self.min {
            Some(value) => value,
            None => i64::MIN,
        };
        let upper = match self.max {
            Some(value) => value,
            None => i64::MAX,
        };
        (lower, upper)
    }

    #[must_use]
    pub const fn inconsistency(self) -> bool {
        let (lower, upper) = self.endpoints();
        super::input_bounds::empty(lower, upper)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExtraFields {
    Unspecified,
    Allow,
    Reject,
}

impl ExtraFields {
    #[must_use]
    pub const fn rejects_extra(self) -> bool {
        matches!(self, Self::Reject)
    }

    #[must_use]
    pub const fn as_option(self) -> Option<bool> {
        match self {
            Self::Unspecified => None,
            Self::Allow => Some(true),
            Self::Reject => Some(false),
        }
    }

    #[must_use]
    pub const fn from_option(value: Option<bool>) -> Self {
        match value {
            None => Self::Unspecified,
            Some(true) => Self::Allow,
            Some(false) => Self::Reject,
        }
    }
}

impl From<Option<bool>> for ExtraFields {
    fn from(value: Option<bool>) -> Self {
        Self::from_option(value)
    }
}

impl Serialize for ExtraFields {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_option().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ExtraFields {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Option::<bool>::deserialize(deserializer).map(Self::from_option)
    }
}

#[cfg(kani)]
impl kani::Arbitrary for ExtraFields {
    fn any() -> Self {
        match kani::any::<u8>() % 3 {
            0 => Self::Unspecified,
            1 => Self::Allow,
            _ => Self::Reject,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Secretness {
    NonSecret,
    Secret,
}

impl Secretness {
    #[must_use]
    pub const fn is_secret(self) -> bool {
        matches!(self, Self::Secret)
    }

    #[must_use]
    pub const fn as_bool(self) -> bool {
        self.is_secret()
    }

    #[must_use]
    pub const fn from_bool(secret: bool) -> Self {
        if secret {
            Self::Secret
        } else {
            Self::NonSecret
        }
    }
}

impl From<bool> for Secretness {
    fn from(secret: bool) -> Self {
        Self::from_bool(secret)
    }
}

impl Serialize for Secretness {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bool(self.as_bool())
    }
}

impl<'de> Deserialize<'de> for Secretness {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        bool::deserialize(deserializer).map(Self::from_bool)
    }
}

#[cfg(kani)]
impl kani::Arbitrary for Secretness {
    fn any() -> Self {
        if kani::any() {
            Self::Secret
        } else {
            Self::NonSecret
        }
    }
}
