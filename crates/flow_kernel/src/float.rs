use crate::{Refusal};

/// Placeholder replaced by the independent interval implementation.
pub fn decide(_goal: &str) -> Result<bool, Refusal> {
    Err(Refusal::Syntax)
}
