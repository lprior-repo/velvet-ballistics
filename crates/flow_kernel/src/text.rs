use crate::Refusal;

/// Decide a regular-language goal by automaton construction.
pub fn decide(_goal: &str) -> Result<bool, Refusal> {
    Err(Refusal::Syntax)
}
