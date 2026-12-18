#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(not(verus_keep_ghost))]
use super::slot::SlotValue;
#[cfg(not(verus_keep_ghost))]
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(verus_keep_ghost), derive(Serialize, Deserialize))]
#[repr(u8)]
#[non_exhaustive]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub enum Taint {
    Clean = 0,
    DerivedFromSecret = 1,
    Secret = 2,
    Random = 3,
    TimeDependent = 4,
}

#[cfg(not(verus_keep_ghost))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlotCell {
    Empty,
    Value { value: SlotValue, taint: Taint },
}

#[cfg(not(verus_keep_ghost))]
impl SlotCell {
    #[must_use]
    pub const fn empty() -> Self {
        Self::Empty
    }

    #[must_use]
    pub const fn value(value: SlotValue, taint: Taint) -> Self {
        Self::Value { value, taint }
    }

    #[must_use]
    pub const fn value_ref(&self) -> Option<&SlotValue> {
        match self {
            Self::Empty => None,
            Self::Value { value, .. } => Some(value),
        }
    }

    #[must_use]
    pub const fn taint(&self) -> Option<Taint> {
        match self {
            Self::Empty => None,
            Self::Value { taint, .. } => Some(*taint),
        }
    }

    #[must_use]
    pub const fn is_initialized(&self) -> bool {
        matches!(self, Self::Value { .. })
    }
}

#[must_use]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == if (match a {
        Taint::Clean => 0u8, Taint::DerivedFromSecret => 1, Taint::Secret => 2,
        Taint::Random => 3, Taint::TimeDependent => 4,
    }) >= (match b {
        Taint::Clean => 0u8, Taint::DerivedFromSecret => 1, Taint::Secret => 2,
        Taint::Random => 3, Taint::TimeDependent => 4,
    }) { a } else { b },
))]
pub fn join_taint(a: Taint, b: Taint) -> Taint {
    let a_disc: u8 = match a {
        Taint::Clean => 0,
        Taint::DerivedFromSecret => 1,
        Taint::Secret => 2,
        Taint::Random => 3,
        Taint::TimeDependent => 4,
    };
    let b_disc: u8 = match b {
        Taint::Clean => 0,
        Taint::DerivedFromSecret => 1,
        Taint::Secret => 2,
        Taint::Random => 3,
        Taint::TimeDependent => 4,
    };
    if a_disc >= b_disc { a } else { b }
}
