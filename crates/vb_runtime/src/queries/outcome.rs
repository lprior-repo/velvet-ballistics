#![forbid(unsafe_code)]

use std::collections::VecDeque;

/// How a client's command ended, as the server saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandOutcome {
    /// The command reached its run and was carried out.
    Applied,
    /// The command was accepted for its run and then dropped.
    Dropped { reason: String },
    /// The command is queued for its run and has not run yet.
    Queued,
    /// Nothing is remembered under this run and ticket.
    Unknown,
}

pub(super) fn record<K: Eq, const LIMIT: usize>(
    entries: &mut VecDeque<(K, CommandOutcome)>,
    key: K,
    outcome: CommandOutcome,
) {
    if let Some((_, current)) = entries.iter_mut().find(|(stored, _)| *stored == key) {
        *current = outcome;
        return;
    }
    while entries.len() >= LIMIT {
        if entries.pop_front().is_none() {
            return;
        }
    }
    entries.push_back((key, outcome));
}

pub(super) fn lookup<K: Eq>(entries: &VecDeque<(K, CommandOutcome)>, key: K) -> CommandOutcome {
    entries
        .iter()
        .rev()
        .find(|(stored, _)| *stored == key)
        .map_or(CommandOutcome::Unknown, |(_, outcome)| outcome.clone())
}

#[cfg(any(test, all(kani, feature = "kani-trace-ring")))]
#[path = "outcome/checks.rs"]
mod checks;
