use serde::{Deserialize, Serialize};

/// Maximum length for an action name.
const MAX_ACTION_NAME_LENGTH: usize = 64;

/// Error type for invalid action names.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ActionNameError {
    /// Action name is empty or whitespace-only.
    #[error("action name is empty")]
    Empty,
    /// Action name exceeds maximum length of 64 characters.
    #[error("action name exceeds maximum length of {MAX_ACTION_NAME_LENGTH} characters")]
    TooLong,
    /// Action name contains whitespace.
    #[error("action name contains whitespace")]
    ContainsWhitespace,
}

/// A validated action name.
///
/// An action name is a non-empty string with no whitespace and at most 64 characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ActionName(String);

impl ActionName {
    /// Creates a new validated action name.
    ///
    /// Leading and trailing whitespace is trimmed before storing so equality,
    /// hashing, serialization, and length invariants match [`ActionName::as_str`].
    /// Returns `Err(ActionNameError)` if the name is empty, too long, or contains whitespace.
    pub fn new(s: impl Into<String>) -> Result<Self, ActionNameError> {
        let s = s.into();
        let trimmed = Self::validate(&s)?;
        if trimmed.len() == s.len() {
            Ok(Self(s))
        } else {
            Ok(Self(trimmed.to_owned()))
        }
    }

    /// Creates a new action name from a string slice, skipping validation.
    ///
    /// Use this constructor ONLY when the input is known at compile time or
    /// is a hardcoded literal that the caller has verified to be non-empty,
    /// free of whitespace, and within `MAX_ACTION_NAME_LENGTH`. Examples:
    /// test fixtures with hardcoded names, `const` tables of action names,
    /// or generated code emitting validated literals.
    ///
    /// Unlike [`ActionName::new`], this constructor does NOT validate the
    /// input and is purely infallible (no Result, no panic). The caller
    /// bears the responsibility for upholding the validation invariants.
    /// The naming convention `from_static_infallible` makes the trust
    /// boundary explicit at the call site.
    ///
    /// For runtime/derived input where the value is not statically known,
    /// use the fallible [`ActionName::new`] and propagate the error.
    pub fn from_static_infallible(s: impl Into<String>) -> Self {
        ActionName(s.into())
    }

    /// Validates an action name string and returns the trimmed slice.
    fn validate(s: &str) -> Result<&str, ActionNameError> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Err(ActionNameError::Empty);
        }
        if trimmed.len() > MAX_ACTION_NAME_LENGTH {
            return Err(ActionNameError::TooLong);
        }
        if trimmed.chars().any(char::is_whitespace) {
            return Err(ActionNameError::ContainsWhitespace);
        }
        Ok(trimmed)
    }

    /// Validates the stored inner string without trimming.
    ///
    /// Used at deserialization boundaries (such as registry validation) so
    /// untrimmed wire payloads cannot bypass `PartialEq`, `Hash`, or length
    /// invariants.
    pub(crate) fn validate_stored(&self) -> Result<(), ActionNameError> {
        if self.0.trim().is_empty() {
            return Err(ActionNameError::Empty);
        }
        if self.0.len() > MAX_ACTION_NAME_LENGTH {
            return Err(ActionNameError::TooLong);
        }
        if self.0.chars().any(char::is_whitespace) {
            return Err(ActionNameError::ContainsWhitespace);
        }
        Ok(())
    }

    /// Returns the action name as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.trim()
    }
}

impl std::fmt::Display for ActionName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl AsRef<str> for ActionName {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

#[cfg(test)]
mod tests {
    use super::{ActionName, ActionNameError};
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    fn hash_of(name: &ActionName) -> u64 {
        let mut hasher = DefaultHasher::new();
        name.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn new_stores_trimmed_name_for_equality_hash_and_serialization() -> Result<(), ActionNameError>
    {
        let canonical = ActionName::new("send-email")?;
        let padded = ActionName::new("  send-email\t\n")?;
        assert_eq!(padded, canonical);
        assert_eq!(hash_of(&padded), hash_of(&canonical));
        assert_eq!(padded.as_str(), "send-email");
        assert_eq!(padded.to_string(), "send-email");
        assert_eq!(padded.validate_stored(), Ok(()));
        Ok(())
    }

    #[test]
    fn validate_stored_rejects_untrimmed_or_oversized_wire_names() {
        let untrimmed = ActionName::from_static_infallible("  send-email  ");
        assert_eq!(
            untrimmed.validate_stored(),
            Err(ActionNameError::ContainsWhitespace)
        );

        let whitespace_only = ActionName::from_static_infallible("   ");
        assert_eq!(
            whitespace_only.validate_stored(),
            Err(ActionNameError::Empty)
        );

        let padded_oversized = ActionName::from_static_infallible(format!("{}a", " ".repeat(64)));
        assert_eq!(
            padded_oversized.validate_stored(),
            Err(ActionNameError::TooLong)
        );
    }
}
