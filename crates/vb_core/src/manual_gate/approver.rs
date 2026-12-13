use serde::{Deserialize, Serialize};

pub const MAX_APPROVER_TEXT_LEN: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApproverRole {
    pub name: String,
}

impl ApproverRole {
    #[must_use]
    pub fn new(name: String) -> Option<Self> {
        if name.trim().is_empty() || name.len() > MAX_APPROVER_TEXT_LEN {
            None
        } else {
            Some(Self { name })
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        !self.name.trim().is_empty() && self.name.len() <= MAX_APPROVER_TEXT_LEN
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApproverId {
    pub value: String,
}

impl ApproverId {
    #[must_use]
    pub fn new(value: String) -> Option<Self> {
        if value.trim().is_empty() || value.len() > MAX_APPROVER_TEXT_LEN {
            None
        } else {
            Some(Self { value })
        }
    }

    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        !self.value.trim().is_empty() && self.value.len() <= MAX_APPROVER_TEXT_LEN
    }
}
