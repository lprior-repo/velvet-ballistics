use super::small_config;
use crate::{RuntimeError, shard::Shard};
use std::{collections::BTreeSet, num::NonZeroU16};
use vb_core::ids::RunId;
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const ROWS: &str = include_str!("../../../tests/fixtures/journal_attempt_slots.txt");
fn check(shard: &Shard, expected: [u16; 3]) {
    for (id, value) in (1..=3).zip(expected) {
        let run = RunId::new(id);
        assert_eq!(shard.journal_attempt_for(run).get(), value);
        let stored = shard.journal_attempts.get(&run).copied();
        assert_eq!(stored, NonZeroU16::new(value).filter(|n| n.get() != 1));
    }
    assert_eq!(
        shard.journal_attempts.len(),
        expected.into_iter().filter(|v| *v != 1).count()
    );
}

fn seeded([a, b, c]: [u16; 3]) -> Result<Shard> {
    let mut config = small_config();
    config.max_active_runs = 2;
    let mut shard = Shard::new(config)?;
    for (key, value) in (1..=3).zip([a, b, c]) {
        if value != 1 {
            let run = RunId::new(key);
            shard.reserve_journal_attempt_slot(run)?;
            shard.publish_journal_attempt(run, NonZeroU16::try_from(value)?);
        }
    }
    Ok(shard)
}

fn replay(row: [u16; 9]) -> Result {
    let [a, b, c, id, n, accepted, x, y, z] = row;
    let mut shard = seeded([a, b, c])?;
    let run = RunId::new(id.into());
    let result = shard.reserve_journal_attempt_slot(run);
    check(&shard, [a, b, c]);
    check_condition!(accepted <= 1);
    if accepted == 1 {
        result?;
        shard.publish_journal_attempt(run, NonZeroU16::try_from(n)?);
    } else {
        check_condition!(matches!(
            result,
            Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 2 })
        ));
    }
    check(&shard, [x, y, z]);
    Ok(())
}

#[test]
fn journal_attempt_slot_edges() -> Result {
    let mut seen = BTreeSet::new();
    for line in ROWS.lines() {
        let fields = line
            .split_whitespace()
            .map(str::parse)
            .collect::<std::result::Result<Vec<u16>, _>>()?;
        let row: [u16; 9] = fields.try_into().map_err(|_| "bad edge")?;
        let [a, b, c, id, n, ..] = row;
        check_condition!(seen.insert((a, b, c, id, n)));
        replay(row)?;
    }
    check_assert_eq!(seen.len(), 19 * 3 * 3);
    Ok(())
}
