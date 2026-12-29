#![forbid(unsafe_code)]

/// Returns whether a checkpoint interval has elapsed at a pause.
#[must_use]
pub(crate) const fn due(rows: u64, last: u64, every: u64, paused: bool) -> bool {
    paused && every != 0 && rows >= last && rows.saturating_sub(last) >= every
}

#[cfg(test)]
mod tests {
    use super::due;

    #[test]
    fn disabled_interval_is_never_due() {
        assert!(!due(100, 0, 0, true));
    }

    #[test]
    fn pause_is_required() {
        assert!(!due(100, 0, 10, false));
    }

    #[test]
    fn interval_requires_enough_new_rows() {
        assert!(!due(9, 0, 10, true));
        assert!(due(10, 0, 10, true));
        assert!(due(10, 10, 1, true));
    }

    #[test]
    fn sequence_regression_is_not_due() {
        assert!(!due(9, 10, 1, true));
    }
}
