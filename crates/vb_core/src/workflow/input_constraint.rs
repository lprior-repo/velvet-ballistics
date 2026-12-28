#![forbid(unsafe_code)]

use super::{Bound, ExtraFields, InputSlotKind, Nullability, Presence, Secretness};
use crate::value::SlotValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompiledInputConstraint {
    pub presence: Presence,
    pub nullability: Nullability,
    pub default_value: Option<SlotValue>,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub min_length: Option<i64>,
    pub max_length: Option<i64>,
    pub element: Option<InputSlotKind>,
    pub extra: ExtraFields,
    pub secretness: Secretness,
    #[serde(default)]
    pub fields: Option<Box<[super::CompiledInputField]>>,
    #[serde(default)]
    pub default_cold: Option<super::InputDefaultValue>,
}

impl CompiledInputConstraint {
    #[must_use]
    pub const fn required() -> Self {
        let mut constraint = Self::unconstrained();
        constraint.presence = Presence::Required;
        constraint
    }

    #[must_use]
    pub const fn unconstrained() -> Self {
        Self {
            presence: Presence::Optional,
            nullability: Nullability::NonNullable,
            default_value: None,
            min: None,
            max: None,
            min_length: None,
            max_length: None,
            element: None,
            extra: ExtraFields::Unspecified,
            secretness: Secretness::NonSecret,
            fields: None,
            default_cold: None,
        }
    }

    #[must_use]
    pub const fn requires_value(&self) -> bool {
        !super::schema_policy::omittable(
            self.presence.is_required(),
            self.default_value.is_some(),
            self.default_cold.is_some(),
        )
    }

    #[must_use]
    pub const fn value_bound(&self) -> Bound {
        Bound::new(self.min, self.max)
    }

    #[must_use]
    pub const fn length_bound(&self) -> Bound {
        Bound::new(self.min_length, self.max_length)
    }
}

impl Default for CompiledInputConstraint {
    fn default() -> Self {
        Self::unconstrained()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum InputConstraintIssue {
    MinExceedsMax,
    MinLengthExceedsMaxLength,
    NegativeLengthBound,
    SchemaCapacity,
    InvalidFieldSchema,
    ConflictingDefaults,
    InvalidDefault,
    KeywordKindMismatch,
}
