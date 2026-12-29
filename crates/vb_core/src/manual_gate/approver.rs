use serde::{Deserialize, Serialize};

pub const MAX_APPROVER_TEXT_LEN: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApproverRole {
    pub name: String,
}

impl ApproverRole {
    #[must_use]
    pub fn new(name: String) -> Option<Self> {
        let name = name.trim().to_owned();
        if !super::gate_identity::text(name.is_empty(), name.len(), MAX_APPROVER_TEXT_LEN) {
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
        super::gate_identity::canonical(
            self.name.len(),
            self.name.trim().len(),
            MAX_APPROVER_TEXT_LEN,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApproverId {
    pub value: String,
}

impl ApproverId {
    #[must_use]
    pub fn new(value: String) -> Option<Self> {
        let value = value.trim().to_owned();
        if !super::gate_identity::text(value.is_empty(), value.len(), MAX_APPROVER_TEXT_LEN) {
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
        super::gate_identity::canonical(
            self.value.len(),
            self.value.trim().len(),
            MAX_APPROVER_TEXT_LEN,
        )
    }
}
