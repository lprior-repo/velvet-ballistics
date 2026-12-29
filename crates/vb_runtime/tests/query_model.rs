#![forbid(unsafe_code)]

#[macro_use]
#[path = "../../vb_storage/src/test_assertions.rs"]
mod test_assertions;

use std::num::NonZeroUsize;
use vb_core::{RunId, RuntimePolicy};
use vb_runtime::queries::{
    CommandOutcome as C, OUTCOME_TABLE_LIMIT, OutcomeKey, OutcomeTable, SET_ASIDE_LIMIT,
};
use vb_runtime::trace::{TraceEvent, TraceRing};
use vb_runtime::{runtime::Runtime, shard::ShardConfig};

type Check<T> = Result<T, Box<dyn std::error::Error>>;

// Each line is a TLC prefix observation. Numeric codes match QueryWindow.tla.
#[test]
fn replay_query_windows() -> Check<()> {
    let rows = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../specs/tla/QueryWindow.rows"
    ))?;
    let mut prefixes = std::collections::BTreeSet::new();
    for line in rows.lines() {
        let row = line
            .split_whitespace()
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()?;
        let [kind, step, ..] = row.as_slice() else {
            return Err(line.to_owned().into());
        };
        check_condition!(
            prefixes.insert((*kind, *step)),
            "duplicate observation: {line}"
        );
        match row.as_slice() {
            [1, steps, a, b, c] => {
                check_assert_eq!(tickets(usize::try_from(*steps)?)?, [*a, *b, *c]);
            }
            [2, steps, drops, pending, first, last] => {
                check_assert_eq!(events(*steps)?, [*drops, *pending, *first, *last]);
            }
            [3, steps, total, first, reason, more, waiting] => {
                check_assert_eq!(
                    aside(usize::try_from(*steps)?)?,
                    [*total, *first, *reason, *more, *waiting]
                );
            }
            _ => return Err(line.to_owned().into()),
        }
    }
    let expected: std::collections::BTreeSet<(u64, u64)> = [(1, 6), (2, 5), (3, 8)]
        .into_iter()
        .flat_map(|(kind, n)| (1..=n).map(move |step| (kind, step)))
        .collect();
    check_assert_eq!(prefixes, expected);
    Ok(())
}

fn tickets(steps: usize) -> Check<[u64; 3]> {
    let key = |run, ticket| OutcomeKey {
        run: RunId::new(run),
        ticket: Some(ticket),
    };
    let [a, b, c] = [key(1, 1), key(1, 2), key(2, 1)];
    let mut table = OutcomeTable::new();
    let drop = C::Dropped {
        reason: "ownership".into(),
    };
    for (k, v) in [
        (a, C::Queued),
        (b, C::Queued),
        (a, C::Applied),
        (c, C::Queued),
        (b, drop.clone()),
        (c, C::Applied),
    ]
    .into_iter()
    .take(steps)
    {
        table.record(k, v);
        // Fill remaining slots after the two oldest keys, so updating
        // the first key must preserve both its position and its neighbour.
        if k == b && table.len() == 2 {
            for ticket in 2..u64::try_from(OUTCOME_TABLE_LIMIT)? {
                table.record(key(9, ticket), C::Queued);
            }
        }
    }
    check_assert_eq!(
        table.len(),
        if steps == 1 { 1 } else { OUTCOME_TABLE_LIMIT }
    );
    let code = |k| -> Check<u64> {
        Ok(match table.lookup(k) {
            C::Unknown => 0,
            C::Queued => 1,
            C::Applied => 2,
            x => {
                check_assert_eq!(x, drop);
                3
            }
        })
    };
    Ok([code(a)?, code(b)?, code(c)?])
}

fn events(steps: u64) -> Check<[u64; 4]> {
    let mut ring = TraceRing::new(2);
    let run = RunId::new(1);
    for i in 1..=steps {
        if i == 4 {
            check_assert_eq!(ring.drain().len(), 2);
        } else {
            check_assert_eq!(ring.push(TraceEvent::RunSubmitted { run }), i != 3);
        }
    }
    let history = ring.numbered(run);
    Ok([
        ring.dropped(),
        u64::try_from(ring.len())?,
        history.first().map_or(u64::MAX, |e| e.0),
        history.last().map_or(u64::MAX, |e| e.0),
    ])
}

fn held_runs(steps: usize) -> Check<Runtime> {
    let config = ShardConfig {
        policy: RuntimePolicy::Relaxed,
        trace_capacity: 2,
        ..ShardConfig::default()
    };
    let mut store = Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)?;
    let padding = 6..u64::try_from(SET_ASIDE_LIMIT)?.saturating_add(4);
    for (run, reason) in [
        (3, 1),
        (2, 1),
        (5, 1),
        (3, 2),
        (4, 1),
        (2, 0),
        (3, 0),
        (4, 0),
    ]
    .into_iter()
    .take(steps)
    {
        if reason == 0 {
            store.remove_set_aside_run(RunId::new(run));
        } else if run == 2 {
            store.register_waiting_run(RunId::new(run), reason.to_string())?;
        } else {
            store.set_aside_run(RunId::new(run), reason.to_string());
        }
        // Insert younger filler records before the third distinct run to force FIFO eviction.
        if run == 3 && reason == 2 && steps >= 5 {
            for i in padding.clone() {
                store.set_aside_run(RunId::new(i), "padding".into());
            }
        }
        if run == 4 && reason == 1 {
            for i in padding.clone() {
                store.remove_set_aside_run(RunId::new(i));
            }
        }
    }
    Ok(store)
}

fn aside(steps: usize) -> Check<[u64; 5]> {
    let store = held_runs(steps)?;
    let (page, more, total) = store.list_set_aside(RunId::new(2), 1);
    check_assert_eq!(store.list_set_aside(RunId::new(2), 0).1, total != 0);
    check_assert_eq!(page.len(), usize::from(total != 0));
    let first = page.first();
    if let Some(entry) = first {
        let (rest, extra, _) =
            store.list_set_aside(RunId::new(entry.run.get().saturating_add(1)), 1);
        check_assert_eq!(extra, total > 2);
        if steps == 5 {
            let (retained, more, _) = store.list_set_aside(RunId::new(2), 3);
            check_condition!(!more);
            check_assert_eq!(
                retained.iter().map(|row| row.run.get()).collect::<Vec<_>>(),
                [2, 3, 4]
            );
        }
        check_assert_eq!(rest.len(), usize::from(more));
    }
    Ok([
        total,
        first.map_or(0, |r| r.run.get()),
        match first {
            None => 0,
            Some(r) if r.reason == "1" => 1,
            Some(r) => {
                check_assert_eq!(r.reason, "2");
                2
            }
        },
        u64::from(more),
        store.waiting_count(),
    ])
}
