#![forbid(unsafe_code)]
//! Compare production frontiers with a set of receipts and a flat timer log.
//! Every rejected write must be observationally atomic.
use proptest::prelude::*;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use vb_core::RunId;
use vb_runtime::shard::timer_wheel::{TimerEntry, TimerWheel};
use vb_runtime::shard::types::PendingTimerKind::{Ask, Wait};
use vb_runtime::shard::{CompletionWatermark as Watermark, CompletionWatermarkError as Error};

const RUN: RunId = RunId::new(1);
const FOREIGN: RunId = RunId::new(2);
type Reply = Result<Vec<u64>, Error>;

struct Ledger {
    through: u64,
    receipts: BTreeSet<u64>,
    waits: BTreeSet<u64>,
    capacity: usize,
    slots: usize,
}

impl Ledger {
    fn apply(&mut self, wait: bool, owner: RunId, seq: u64) -> Reply {
        if !wait && owner != RUN {
            return Err(Error::WrongRun {
                expected: RUN,
                actual: owner,
            });
        }
        if seq == 0 {
            return Err(Error::InvalidSequence { seq });
        }
        if wait {
            if seq > self.through && !self.waits.contains(&seq) {
                if self.waits.len() == self.slots {
                    return Err(Error::QueueFull {
                        capacity: self.slots,
                    });
                }
                self.waits.insert(seq);
            }
            return Ok(Vec::new());
        }
        if seq <= self.through || self.receipts.contains(&seq) {
            return Err(Error::Duplicate { seq });
        }
        if seq.abs_diff(self.through) > 1 && self.receipts.len() == self.capacity {
            return Err(Error::QueueFull {
                capacity: self.capacity,
            });
        }
        self.receipts.insert(seq);
        let mut prefix = Vec::new();
        while let Some(&first) = self.receipts.first() {
            if first.abs_diff(self.through) != 1 {
                break;
            }
            self.through = first;
            prefix.push(first);
            self.receipts.pop_first();
        }
        self.waits.retain(|seq| *seq > self.through);
        Ok(prefix)
    }
}

fn history(
    start: u64,
    capacity: usize,
    slots: usize,
    ops: &[(u8, u8)],
) -> Result<(), TestCaseError> {
    let mut actual = Watermark::from_boundary(RUN, start, capacity, slots);
    let mut ledger = Ledger {
        through: start,
        receipts: BTreeSet::new(),
        waits: BTreeSet::new(),
        capacity,
        slots,
    };
    prop_assert_eq!(actual.boundary(), start);
    for &(kind, arg) in ops {
        let before = actual.clone();
        let seq = match arg {
            0 => 0,
            1 => u64::MAX,
            2 => ledger.through,
            3..=6 => ledger.through.saturating_add(1),
            _ => start.saturating_add(u64::from(arg.saturating_sub(6))),
        };
        if kind == 0 {
            // Reconstruct only committed state. Unconfirmed replies must be re-sent.
            actual = Watermark::from_boundary(RUN, actual.boundary(), capacity, slots);
            ledger.receipts.clear();
            ledger.waits.clear();
        } else {
            let wait = kind <= 2;
            let owner = if kind == 3 { FOREIGN } else { RUN };
            let expected = ledger.apply(wait, owner, seq);
            let reply = if wait {
                actual.register_waiter(seq).map(|()| Vec::new())
            } else {
                match actual.complete(owner, seq) {
                    Ok(drain) => {
                        prop_assert_eq!(drain.boundary, ledger.through);
                        Ok(drain.drained.into_vec())
                    }
                    Err(e) => Err(e),
                }
            };
            if reply.is_err() {
                prop_assert_eq!(&actual, &before);
            }
            prop_assert_eq!(reply, expected);
        }
        prop_assert_eq!(actual.boundary(), ledger.through);
        prop_assert!(actual.boundary() >= before.boundary());
        prop_assert_eq!(actual.pending_len(), ledger.receipts.len());
        prop_assert_eq!(actual.waiter_len(), ledger.waits.len());
        prop_assert!(actual.pending_len() <= capacity);
        prop_assert!(actual.waiter_len() <= slots);
    }
    Ok(())
}

fn timer_history(ops: &[(u8, u8, u8)]) -> Result<(), TestCaseError> {
    let mut wheel = TimerWheel::new();
    let mut log = Vec::<TimerEntry>::new();
    let mut now = Instant::now();
    for &(kind, id, offset) in ops {
        let run = RunId::new(u64::from(id));
        let at = now
            .checked_add(Duration::from_millis(u64::from(offset)))
            .ok_or_else(|| TestCaseError::fail("virtual deadline overflow"))?;
        let previous = log.iter().find(|e| e.run == run).copied();
        match kind {
            0..=2 => {
                let generation = previous.map_or(1, |e| e.generation.saturating_add(1));
                let kind = if kind == 0 { Wait } else { Ask };
                prop_assert_eq!(wheel.insert(run, at, kind), Ok(()));
                log.retain(|e| e.run != run);
                log.push(TimerEntry {
                    run,
                    generation,
                    deadline: at,
                    kind,
                });
            }
            3 => {
                prop_assert_eq!(wheel.cancel(run), previous.is_some());
                prop_assert!(!wheel.cancel(run));
                log.retain(|e| e.run != run);
            }
            _ => {
                now = at;
                let mut due: Vec<_> = log.iter().copied().filter(|e| e.deadline <= now).collect();
                due.sort_by_key(|e| e.deadline);
                prop_assert_eq!(wheel.fire_expired(now), due);
                prop_assert!(wheel.fire_expired(now).is_empty());
                log.retain(|e| e.deadline > now);
            }
        }
        prop_assert_eq!(wheel.len(), log.len());
        prop_assert_eq!(wheel.is_empty(), log.is_empty());
        prop_assert_eq!(wheel.next_deadline(), log.iter().map(|e| e.deadline).min());
        for key in 0..4 {
            let owner = RunId::new(key);
            let expected = log.iter().find(|e| e.run == owner).copied();
            prop_assert_eq!(wheel.get_entry(owner), expected);
            prop_assert_eq!(wheel.get_kind(owner), expected.map(|e| e.kind));
        }
    }
    log.sort_by_key(|e| e.deadline);
    prop_assert_eq!(
        wheel.fire_expired(
            now.checked_add(Duration::from_secs(1))
                .ok_or_else(|| TestCaseError::fail("final deadline overflow"))?
        ),
        log
    );
    prop_assert_eq!(wheel.next_deadline(), None);
    prop_assert!(wheel.is_empty());
    Ok(())
}

proptest! {
    #[test]
    fn receipt_histories_match_ledger(
        start in prop_oneof![Just(0u64), (0u64..20).prop_map(|n| u64::MAX.saturating_sub(n)), any::<u64>()],
        capacity in 0usize..9,
        slots in 0usize..9,
        ops in prop::collection::vec((0u8..9, 0u8..21), 1..129),
    ) {
        history(start, capacity, slots, &ops)?;
    }

    #[test]
    fn timers_match_ordered_log(
        ops in prop::collection::vec((0u8..6, 0u8..4, 0u8..6), 1..129),
    ) {
        timer_history(&ops)?;
    }

    #[test]
    fn full_backlog_drains_across_last_representable_sequence(
        n in 1u64..65,
    ) {
        let start = u64::MAX.saturating_sub(n);
        let slots = usize::try_from(n).map_err(|_| TestCaseError::fail("small capacity"))?;
        let mut w = Watermark::from_boundary(RUN, start, slots.saturating_sub(1), slots);
        for seq in (start.saturating_add(1)..=u64::MAX).rev() {
            prop_assert_eq!(w.register_waiter(seq), Ok(()));
            prop_assert_eq!(w.register_waiter(seq), Ok(()));
            if seq > start.saturating_add(1) {
                let pending = w
                    .complete(RUN, seq)
                    .map_err(|e| TestCaseError::fail(e.to_string()))?;
                prop_assert!(pending.drained.is_empty());
                prop_assert_eq!(pending.boundary, start);
            }
        }
        let end = w
            .complete(RUN, start.saturating_add(1))
            .map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert_eq!(
            end.drained.into_vec(),
            (start.saturating_add(1)..=u64::MAX).collect::<Vec<_>>()
        );
        prop_assert_eq!(end.boundary, u64::MAX);
        prop_assert_eq!(w.pending_len(), 0);
        prop_assert_eq!(w.waiter_len(), 0);
        let sealed = w.clone();
        prop_assert_eq!(
            w.complete(RUN, u64::MAX),
            Err(Error::Duplicate { seq: u64::MAX })
        );
        prop_assert_eq!(w.complete(RUN, 0), Err(Error::InvalidSequence { seq: 0 }));
        prop_assert_eq!(w, sealed);
    }
}
