#![forbid(unsafe_code)]

use vb_core::RunId;
use vb_runtime::queries::{
    CommandOutcome::{self, Applied, Dropped, Queued, Unknown},
    OUTCOME_TABLE_LIMIT, OutcomeKey, OutcomeTable,
};

fn key(run: u64, ticket: Option<u64>) -> OutcomeKey {
    OutcomeKey {
        run: RunId::new(run),
        ticket,
    }
}

fn dropped(reason: &str) -> CommandOutcome {
    Dropped {
        reason: reason.to_owned(),
    }
}

// Put unrelated, younger keys behind the witnesses so the next insert
// crosses the real production boundary. Never touch a witness during fill.
fn fill(table: &mut OutcomeTable) {
    for ticket in (0u64..).take(OUTCOME_TABLE_LIMIT.saturating_sub(table.len())) {
        table.record(key(99, Some(ticket)), Queued);
    }
    assert_eq!(table.len(), OUTCOME_TABLE_LIMIT);
}

#[test]
fn repeated_drop_replacement_does_not_protect_ticket_zero_from_eviction() {
    let mut table = OutcomeTable::new();
    let zero = key(0, Some(0));
    let absent = key(0, None);
    table.record(zero, Queued);
    table.record(absent, Queued);
    fill(&mut table);
    table.record(zero, dropped("busy"));
    table.record(zero, dropped("expired"));
    assert_eq!(table.lookup(zero), dropped("expired"));
    table.record(key(1, Some(0)), Queued);
    assert_eq!(table.lookup(zero), Unknown);
    assert_eq!(table.lookup(absent), Queued);
    assert_eq!(table.lookup(key(1, Some(0))), Queued);
}

#[test]
fn late_completion_after_eviction_reenters_as_the_youngest_ticket() {
    let mut table = OutcomeTable::new();
    let [first, second, third] = [0, 1, 2].map(|run| key(run, Some(0)));
    table.record(first, Queued);
    table.record(second, Queued);
    fill(&mut table);
    table.record(third, Queued);
    assert_eq!(table.lookup(first), Unknown);
    table.record(first, Applied);
    assert_eq!(table.lookup(second), Unknown);
    table.record(first, dropped("late"));
    assert_eq!(table.lookup(first), dropped("late"));
    assert_eq!(table.lookup(third), Queued);
    assert_eq!(table.len(), OUTCOME_TABLE_LIMIT);
}

#[test]
fn applied_after_drop_keeps_original_age_across_two_evictions() {
    let mut table = OutcomeTable::new();
    let [first, second, third] = [0, 1, 2].map(|run| key(run, Some(0)));
    for k in [first, second, third] {
        table.record(k, Queued);
    }
    fill(&mut table);
    table.record(second, dropped("retry"));
    table.record(second, Applied);
    table.record(key(0, Some(1)), Queued);
    assert_eq!(table.lookup(first), Unknown);
    assert_eq!(table.lookup(second), Applied);
    table.record(third, dropped("busy"));
    table.record(first, Applied);
    assert_eq!(table.lookup(second), Unknown);
    assert_eq!(table.lookup(third), dropped("busy"));
    assert_eq!(table.lookup(first), Applied);
}
