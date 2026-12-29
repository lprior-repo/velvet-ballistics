use std::sync::Arc;

use super::{RunId, RuntimeJournalEvent, Shard, StepIdx, small_config};
use crate::engine::drive::loop_step::tick_rows::may_start_step;
use crate::engine::types::{EvidenceCollector, RuntimeEngineError};
use crate::journal::QueuedStorageRuntimeJournal;
use crate::runtime::tlc_paths::Check;
use vb_storage::{EventSeq, FjallJournal, JournalWriterQueue, StorageLimits};

// Independent constants from TickRowBudget.cfg, not the production kernels.
const MAX_ROOM: usize = 19;
const CAP: usize = 14;
const WORST: usize = 6;
const TRAILER: usize = 4;

fn queued(db: &Arc<FjallJournal>, capacity: usize) -> Check<Shard> {
    let queue = JournalWriterQueue::new(capacity, 1, StorageLimits::DEFAULT)?;
    let journal = QueuedStorageRuntimeJournal::shared_journaled(db.clone(), Arc::new(queue));
    Ok(Shard::new_with_journal(small_config(), journal)?)
}

fn replay(row: &str, limit: usize, budget: u64) -> Check<()> {
    let fields: Vec<_> = row.split('|').collect();
    let [kind, _, rows, units, after] = fields.as_slice() else {
        return Err(format!("invalid tick row: {row}").into());
    };
    let rows = rows.parse::<usize>()?;
    let units = units.parse::<u64>()?;
    let after = after.parse::<usize>()?;
    let admitted = units < budget && may_start_step(rows, limit, WORST);
    match *kind {
        "Start" => check_condition!(admitted && after <= limit, "{row}"),
        "End" => check_condition!(!admitted || after == 0, "{row}"),
        _ => return Err(format!("unknown tick action: {row}").into()),
    }
    Ok(())
}

fn check_room(shard: &Shard, evidence: &mut EvidenceCollector, room: usize) -> Check<usize> {
    check_assert_eq!(shard.journal.batch_room()?, Some(room));
    let expected = CAP.min(room.saturating_sub(TRAILER));
    for requested in [0, 1, 3] {
        let budget = shard.cap_tick_rows(evidence, requested)?;
        check_assert_eq!(evidence.tick_row_limit(), expected, "room={room}");
        check_assert_eq!(budget, requested.min(u64::try_from(expected / WORST)?));
    }
    let budget = shard.cap_tick_rows(evidence, 3)?;
    let fixture = include_str!("../../../tests/fixtures/tick_row_budget.txt");
    let mut count = 0_usize;
    for row in fixture.lines() {
        if row
            .split('|')
            .nth(1)
            .ok_or("missing room")?
            .parse::<usize>()?
            == room
        {
            replay(row, evidence.tick_row_limit(), budget)?;
            count = count.strict_add(1);
        }
    }
    check_condition!(count > 0, "no TLC rows for room={room}");
    Ok(count)
}

fn visit_rooms(mut visit: impl FnMut(&Shard, &mut EvidenceCollector, usize) -> Check) -> Check {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let shard = queued(&db, MAX_ROOM)?;
    let mut evidence = EvidenceCollector::with_capacity(CAP);
    for room in (0..=MAX_ROOM).rev() {
        visit(&shard, &mut evidence, room)?;
        if room > 0 {
            let event = RuntimeJournalEvent::WaitResolved {
                run: RunId::new(1),
                step: StepIdx::ZERO,
            };
            let seq = EventSeq::new(u64::try_from(MAX_ROOM.strict_sub(room))?);
            shard.journal.append_sequenced(event, seq)?;
        }
    }
    Ok(())
}

/// Observe the collector cap and returned unit budget for each real queue room.
/// Work = 3 in TickRowBudget.cfg, so the request cannot mask the room limit.
pub(crate) fn tick_room_observations() -> Check<Vec<(usize, usize)>> {
    let mut observations = Vec::new();
    visit_rooms(|shard, evidence, room| {
        check_assert_eq!(shard.journal.batch_room()?, Some(room));
        let units = shard.cap_tick_rows(evidence, 3)?;
        observations.push((evidence.tick_row_limit(), usize::try_from(units)?));
        Ok(())
    })?;
    observations.reverse();
    Ok(observations)
}

#[test]
fn tick_row_replays_tlc_rows() -> Check<()> {
    let mut count = 0_usize;
    visit_rooms(|shard, evidence, room| {
        count = count.strict_add(check_room(shard, evidence, room)?);
        Ok(())
    })?;
    check_assert_eq!(
        count,
        include_str!("../../../tests/fixtures/tick_row_budget.txt")
            .lines()
            .count()
    );
    Ok(())
}

#[test]
fn tick_row_rejects_static_shortfall() -> Check<()> {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    for (capacity, buffer) in [(9, CAP), (10, 5)] {
        let shard = queued(&db, capacity)?;
        let mut evidence = EvidenceCollector::with_capacity(buffer);
        evidence.limit_tick_rows(2);
        check_condition!(matches!(
            shard.cap_tick_rows(&mut evidence, 1),
            Err(RuntimeEngineError::Core(
                vb_core::engine::EngineError::EvidenceCapacityExceeded {
                    capacity: 5,
                    len: 0,
                    ..
                }
            ))
        ));
        check_assert_eq!(evidence.tick_row_limit(), 2);
    }
    let mut evidence = EvidenceCollector::with_capacity(WORST);
    check_assert_eq!(queued(&db, 10)?.cap_tick_rows(&mut evidence, 2)?, 1);
    check_assert_eq!(evidence.tick_row_limit(), WORST);
    Ok(())
}
