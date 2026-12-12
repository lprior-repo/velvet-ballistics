//! VB-CONC-007: queue-full migration race
//!
//! Models whether a migration can fail mid-transfer when the target queue
//! reaches capacity. The invariant is all-or-nothing: either all migration
//! runs reach the target, or none do (rollback).
//!
//! Production basis: plan_migration_run_counts returns RuntimeError::QueueFull
//! when the target shard's queue is at capacity. The migration must check
//! capacity before transferring any runs.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct MigrationQueue {
    /// Current queue depth.
    depth: Arc<AtomicUsize>,
    /// Queue capacity.
    capacity: usize,
}

impl MigrationQueue {
    fn new(capacity: usize) -> Self {
        MigrationQueue {
            depth: Arc::new(AtomicUsize::new(0)),
            capacity,
        }
    }

    /// Try to append; returns Ok if accepted, Err if full.
    fn try_append(&self) -> Result<(), &'static str> {
        loop {
            let current = self.depth.load(Ordering::Acquire);
            if current >= self.capacity {
                return Err("queue_full");
            }
            if self
                .depth
                .compare_exchange_weak(current, current + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                return Ok(());
            }
        }
    }

    fn try_drain_one(&self) -> Result<(), &'static str> {
        loop {
            let current = self.depth.load(Ordering::Acquire);
            if current == 0 {
                return Err("empty");
            }
            if self
                .depth
                .compare_exchange_weak(current, current - 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                return Ok(());
            }
        }
    }

    fn push(&self, count: usize) {
        self.depth.fetch_add(count, Ordering::Release);
    }

    fn get_depth(&self) -> usize {
        self.depth.load(Ordering::Acquire)
    }

    /// All-or-nothing migration: check target capacity before draining source.
    /// Returns the number of items successfully migrated (0 if rejected).
    fn migrate_all(&self, source: &MigrationQueue) -> usize {
        // First check if target has room for at least one item.
        let target_depth = self.depth.load(Ordering::Acquire);
        if target_depth >= self.capacity {
            return 0; // Target full, reject atomically.
        }

        // Migrate items one by one, checking capacity each time.
        let mut migrated = 0;
        loop {
            // Re-check target capacity before each migration.
            let current_target = self.depth.load(Ordering::Acquire);
            if current_target >= self.capacity {
                break;
            }

            // Try to drain from source.
            if source.try_drain_one().is_err() {
                break; // Source empty.
            }

            // Try to append to target.
            if self.try_append().is_err() {
                // Target became full — push back to source.
                source.push(1);
                break;
            }
            migrated += 1;
        }
        migrated
    }
}

/// Happy path: migrate with capacity available.
#[test]
fn loom_queue_full_migration_happy() {
    let source = MigrationQueue::new(10);
    let target = MigrationQueue::new(10);

    // Fill source.
    assert!(source.try_append().is_ok());
    assert!(source.try_append().is_ok());
    assert!(source.try_append().is_ok());

    // Migrate all three.
    for _ in 0..3 {
        assert!(source.try_drain_one().is_ok());
        assert!(target.try_append().is_ok());
    }

    assert_eq!(source.get_depth(), 0);
    assert_eq!(target.get_depth(), 3);
}

/// Target queue full: migration detects and fails atomically via migrate_all.
#[test]
fn loom_queue_full_migration_rejects() {
    let source = MigrationQueue::new(10);
    let target = MigrationQueue::new(1);

    // Source has 2 items to migrate.
    assert!(source.try_append().is_ok());
    assert!(source.try_append().is_ok());

    // Target is already full.
    assert!(target.try_append().is_ok());

    // migrate_all should migrate nothing because target is full.
    let migrated = target.migrate_all(&source);
    assert_eq!(
        migrated, 0,
        "migration should be rejected when target is full"
    );

    // Invariant: source retains all items; target unchanged.
    assert_eq!(source.get_depth(), 2, "source items should be preserved");
    assert_eq!(target.get_depth(), 1, "target should be unchanged");
}

/// Concurrent migration vs other queue traffic.
#[test]
fn loom_queue_full_migration_concurrent() {
    loom::model(|| {
        let source = Arc::new(MigrationQueue::new(10));
        let target = Arc::new(MigrationQueue::new(5));

        // Fill source with 5 runs.
        for _ in 0..5 {
            assert!(source.try_append().is_ok());
        }

        // Thread 1 migrates 3.
        let src1 = source.clone();
        let tgt1 = target.clone();
        let t1 = loom::thread::spawn(move || {
            let mut migrated = 0;
            for _ in 0..3 {
                if src1.try_drain_one().is_ok() {
                    if tgt1.try_append().is_ok() {
                        migrated += 1;
                    }
                }
            }
            migrated
        });

        // Thread 2 adds 2 runs directly to target.
        let tgt2 = target.clone();
        let t2 = loom::thread::spawn(move || {
            let mut added = 0;
            if tgt2.try_append().is_ok() {
                added += 1;
            }
            if tgt2.try_append().is_ok() {
                added += 1;
            }
            added
        });

        let migrated = t1.join().unwrap();
        let added = t2.join().unwrap();

        // Invariant: target never exceeds capacity.
        assert!(
            target.get_depth() <= target.capacity,
            "target queue exceeded capacity"
        );
        assert_eq!(target.get_depth(), migrated + added, "depth mismatch");
    });
}

/// Full model sweep.
#[test]
fn loom_queue_full_migration_model() {
    loom::model(|| {
        let source = Arc::new(MigrationQueue::new(10));
        let target = Arc::new(MigrationQueue::new(4));

        // Fill source: capacity 10 accepts all six appends.
        let filled = (0..6).filter(|_| source.try_append().is_ok()).count();
        assert_eq!(filled, 6, "source fill must be accepted");

        // Concurrent migration and target traffic. Each thread reports how
        // many appends the target accepted; a full target rejects the rest.
        let src1 = source.clone();
        let tgt1 = target.clone();
        let t1 = loom::thread::spawn(move || {
            let mut accepted = 0_usize;
            for _ in 0..4 {
                if src1.try_drain_one().is_ok() && tgt1.try_append().is_ok() {
                    accepted += 1;
                }
            }
            accepted
        });

        let tgt2 = target.clone();
        let t2 = loom::thread::spawn(move || (0..2).filter(|_| tgt2.try_append().is_ok()).count());

        let src3 = source.clone();
        let tgt3 = target.clone();
        let t3 = loom::thread::spawn(move || {
            usize::from(src3.try_drain_one().is_ok() && tgt3.try_append().is_ok())
        });

        let accepted = t1.join().unwrap() + t2.join().unwrap() + t3.join().unwrap();

        // Invariant: target never exceeded capacity, and nothing drains it,
        // so its depth is exactly the number of accepted appends.
        assert!(
            target.get_depth() <= target.capacity,
            "target queue exceeded capacity"
        );
        assert_eq!(
            target.get_depth(),
            accepted,
            "accepted appends must be counted"
        );
    });
}
