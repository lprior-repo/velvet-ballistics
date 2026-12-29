#![forbid(unsafe_code)]

#[macro_use]
#[path = "../../vb_storage/src/test_assertions.rs"]
mod test_assertions;

use std::collections::BTreeMap;
use vb_core::RunId;
use vb_runtime::queries::{CommandOutcome, OutcomeKey, OutcomeTable, SetAsideStore};

type Check = Result<(), Box<dyn std::error::Error>>;

fn check_pages(store: &SetAsideStore, expected: &BTreeMap<u64, String>) -> Check {
    check_assert_eq!(store.total(), u64::try_from(expected.len())?);
    for start in [0, 1, 7, 10, 11, 15, 20, 255, u64::MAX] {
        let eligible = expected.range(start..);
        for limit in [0, 1, 2, 3, 8, u32::MAX] {
            let (page, more) = store.page(RunId::new(start), limit);
            let count = usize::try_from(limit)?;
            let actual = page.iter().map(|row| (row.run.get(), &row.reason));
            let wanted = eligible
                .clone()
                .take(count)
                .map(|(&id, reason)| (id, reason));
            check_condition!(
                actual.eq(wanted),
                "wrong page at {start} limit {limit}: {page:?}"
            );
            check_assert_eq!(more, eligible.clone().count() > count);
        }
    }
    Ok(())
}

#[test]
fn pages_preserve_cursor_order_across_replacement_and_removal() -> Check {
    let mut expected = BTreeMap::new();
    let mut store = SetAsideStore::new();
    check_pages(&store, &expected)?;
    for (id, reason) in [
        (10, 1),
        (20, 2),
        (30, 3),
        (7, 4),
        (15, 5),
        (10, 42),
        (0, 0),
        (255, 5),
        (u64::MAX, 0),
    ] {
        store.record(RunId::new(id), reason.to_string());
        drop(expected.insert(id, reason.to_string()));
        check_pages(&store, &expected)?;
    }
    for id in [7, 14, 0, 255, 7, 10, 15, 20, 30, u64::MAX] {
        store.remove(RunId::new(id));
        drop(expected.remove(&id));
        check_pages(&store, &expected)?;
    }
    Ok(())
}

#[test]
fn ticket_replacement_never_changes_a_peer_or_aliases_absent_with_zero() {
    use CommandOutcome::{Applied, Dropped, Queued, Unknown};
    let mut table = OutcomeTable::new();
    let mut expected = BTreeMap::new();
    let records = [
        (1, Some(27), Queued),
        (2, Some(27), Queued),
        (1, Some(27), Applied),
        (1, None, Queued),
        (1, Some(0), Applied),
        (
            2,
            Some(27),
            Dropped {
                reason: "late".into(),
            },
        ),
        (1, Some(27), Applied),
        (
            1,
            None,
            Dropped {
                reason: "full".into(),
            },
        ),
    ];
    for (id, ticket, status) in records {
        table.record(
            OutcomeKey {
                run: RunId::new(id),
                ticket,
            },
            status.clone(),
        );
        drop(expected.insert((id, ticket), status));
        assert_eq!(table.len(), expected.len());
        for peer in [0, 1, 2] {
            for ticket in [None, Some(0), Some(27), Some(u64::MAX)] {
                let key = OutcomeKey {
                    run: RunId::new(peer),
                    ticket,
                };
                assert_eq!(
                    &table.lookup(key),
                    expected.get(&(peer, ticket)).unwrap_or(&Unknown)
                );
            }
        }
    }
}
