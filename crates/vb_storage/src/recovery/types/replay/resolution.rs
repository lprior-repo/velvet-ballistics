#![forbid(unsafe_code)]

use std::collections::HashSet;
use std::hash::Hash;

pub(super) enum Outcome {
    Completed,
    Failed,
}

pub(super) fn record<K: Eq + Hash>(
    completed: &mut HashSet<K>,
    failed: &mut HashSet<K>,
    key: K,
    outcome: Outcome,
) {
    match outcome {
        Outcome::Completed => completed.insert(key),
        Outcome::Failed => failed.insert(key),
    };
}

pub(super) fn resolved<K: Eq + Hash>(completed: &HashSet<K>, failed: &HashSet<K>, key: &K) -> bool {
    completed.contains(key) || failed.contains(key)
}
