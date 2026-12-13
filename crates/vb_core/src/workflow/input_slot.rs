#![forbid(unsafe_code)]

use super::CompiledInputConstraint;
use crate::ids::{ExprIdx, SlotIdx, StepIdx};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExprBranch {
    pub condition: ExprIdx,
    pub target: StepIdx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotBranch {
    pub condition: SlotIdx,
    pub target: StepIdx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum InputSlotKind {
    Null,
    Bool,
    I64,
    F64,
    Symbol,
    List,
    Object,
    Blob,
    Any,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledInputSlot {
    pub slot: SlotIdx,
    pub kind: InputSlotKind,
    #[serde(default)]
    pub constraint: CompiledInputConstraint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Presence {
    Required,
    Optional,
}

impl Presence {
    #[must_use]
    pub const fn is_optional(self) -> bool {
        matches!(self, Self::Optional)
    }

    #[must_use]
    pub const fn is_required(self) -> bool {
        matches!(self, Self::Required)
    }

    #[must_use]
    pub const fn as_bool(self) -> bool {
        self.is_optional()
    }

    #[must_use]
    pub const fn from_bool(optional: bool) -> Self {
        if optional {
            Self::Optional
        } else {
            Self::Required
        }
    }
}

impl From<bool> for Presence {
    fn from(optional: bool) -> Self {
        Self::from_bool(optional)
    }
}

impl Serialize for Presence {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bool(self.as_bool())
    }
}

impl<'de> Deserialize<'de> for Presence {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        bool::deserialize(deserializer).map(Self::from_bool)
    }
}

#[cfg(kani)]
impl kani::Arbitrary for Presence {
    fn any() -> Self {
        if kani::any() {
            Self::Optional
        } else {
            Self::Required
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Nullability {
    NonNullable,
    Nullable,
}

impl Nullability {
    #[must_use]
    pub const fn allows_null(self) -> bool {
        matches!(self, Self::Nullable)
    }

    #[must_use]
    pub const fn as_bool(self) -> bool {
        self.allows_null()
    }

    #[must_use]
    pub const fn from_bool(nullable: bool) -> Self {
        if nullable {
            Self::Nullable
        } else {
            Self::NonNullable
        }
    }
}

impl From<bool> for Nullability {
    fn from(nullable: bool) -> Self {
        Self::from_bool(nullable)
    }
}

impl Serialize for Nullability {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bool(self.as_bool())
    }
}

impl<'de> Deserialize<'de> for Nullability {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        bool::deserialize(deserializer).map(Self::from_bool)
    }
}

#[cfg(kani)]
impl kani::Arbitrary for Nullability {
    fn any() -> Self {
        if kani::any() {
            Self::Nullable
        } else {
            Self::NonNullable
        }
    }
}
