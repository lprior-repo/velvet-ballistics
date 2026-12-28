const CALLS: [&str; 2] = ["name_rules::bounded", "name_rules::nonempty"];

#[path = "crates/vb_core/src/action/name.rs"]
mod name_pins {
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

}
}
