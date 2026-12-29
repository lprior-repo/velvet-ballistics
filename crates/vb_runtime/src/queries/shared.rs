use super::{CommandOutcome, OutcomeKey, OutcomeTable};

/// Shared by the owning runtime and its shards, not by unrelated runtimes.
#[derive(Debug, Default, Clone)]
pub struct SharedOutcomes(std::sync::Arc<std::sync::Mutex<OutcomeTable>>);

impl SharedOutcomes {
    pub fn record(&self, key: OutcomeKey, outcome: CommandOutcome) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .record(key, outcome);
    }

    #[must_use]
    pub fn lookup(&self, key: OutcomeKey) -> CommandOutcome {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .lookup(key)
    }
}
