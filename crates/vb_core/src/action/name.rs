use serde::{Deserialize, Serialize};

const MAX_ACTION_NAME_LENGTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ActionNameError {
    #[error("action name is empty")]
    Empty,
    #[error("action name exceeds maximum length of {MAX_ACTION_NAME_LENGTH} characters")]
    TooLong,
    #[error("action name contains whitespace")]
    ContainsWhitespace,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ActionName(String);

impl ActionName {
    pub fn new(s: impl Into<String>) -> Result<Self, ActionNameError> {
        let s = s.into();
        let trimmed = Self::validate(&s)?;
        if trimmed.len() == s.len() {
            Ok(Self(s))
        } else {
            Ok(Self(trimmed.to_owned()))
        }
    }

    pub fn from_static_infallible(s: impl Into<String>) -> Self {
        ActionName(s.into())
    }

    fn validate(s: &str) -> Result<&str, ActionNameError> {
        let trimmed = s.trim();
        if !super::name_rules::nonempty(trimmed.len()) {
            return Err(ActionNameError::Empty);
        }
        if !super::name_rules::bounded(trimmed.len(), MAX_ACTION_NAME_LENGTH) {
            return Err(ActionNameError::TooLong);
        }
        if trimmed.chars().any(char::is_whitespace) {
            return Err(ActionNameError::ContainsWhitespace);
        }
        Ok(trimmed)
    }

    pub(crate) fn validate_stored(&self) -> Result<(), ActionNameError> {
        if !super::name_rules::nonempty(self.0.trim().len()) {
            return Err(ActionNameError::Empty);
        }
        if !super::name_rules::bounded(self.0.len(), MAX_ACTION_NAME_LENGTH) {
            return Err(ActionNameError::TooLong);
        }
        if self.0.chars().any(char::is_whitespace) {
            return Err(ActionNameError::ContainsWhitespace);
        }
        Ok(())
    }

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
    fn new_stores_trimmed_name_for_equality_hash_and_serialization()
    -> Result<(), Box<dyn std::error::Error>> {
        let canonical = ActionName::new("send-email")?;
        let padded = ActionName::new("  send-email\t\n")?;
        check_assert_eq!(padded, canonical);
        check_assert_eq!(hash_of(&padded), hash_of(&canonical));
        check_assert_eq!(padded.as_str(), "send-email");
        check_assert_eq!(padded.to_string(), "send-email");
        check_assert_eq!(padded.validate_stored(), Ok(()));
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
