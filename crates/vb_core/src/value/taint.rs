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

/// Secrecy decides first, so a value that touched a secret stays under the secret rules
/// whatever else it touched. The order is not the wire order of the enum.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match taint {
        Taint::Clean => 0u8, Taint::Random => 1, Taint::TimeDependent => 2,
        Taint::DerivedFromSecret => 3, Taint::Secret => 4,
    }),
))]
const fn join_rank(taint: Taint) -> u8 {
    match taint {
        Taint::Clean => 0,
        Taint::Random => 1,
        Taint::TimeDependent => 2,
        Taint::DerivedFromSecret => 3,
        Taint::Secret => 4,
    }
}

#[must_use]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if a == Taint::Secret || b == Taint::Secret { Taint::Secret }
        else if a == Taint::DerivedFromSecret || b == Taint::DerivedFromSecret { Taint::DerivedFromSecret }
        else if a == Taint::TimeDependent || b == Taint::TimeDependent { Taint::TimeDependent }
        else if a == Taint::Random || b == Taint::Random { Taint::Random }
        else { Taint::Clean }),
))]
pub fn join_taint(a: Taint, b: Taint) -> Taint {
    let a_disc: u8 = join_rank(a);
    let b_disc: u8 = join_rank(b);
    if a_disc >= b_disc { a } else { b }
}

/// Whether a label says at least what is required of it, so that taking the
/// value under it hides nothing.
#[must_use]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match required {
        Taint::Clean => true,
        Taint::Random => !(supplied is Clean),
        Taint::TimeDependent => !(supplied is Clean) && !(supplied is Random),
        Taint::DerivedFromSecret => supplied is DerivedFromSecret || supplied is Secret,
        Taint::Secret => supplied is Secret,
    }),
))]
pub const fn covers_taint(required: Taint, supplied: Taint) -> bool {
    join_rank(supplied) >= join_rank(required)
}

/// Whether the value itself came from a secret, directly or through an action.
#[must_use]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (taint == Taint::Secret || taint == Taint::DerivedFromSecret),
))]
pub const fn carries_secret(taint: Taint) -> bool {
    matches!(taint, Taint::Secret | Taint::DerivedFromSecret)
}
