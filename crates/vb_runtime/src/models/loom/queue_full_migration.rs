use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct MigrationQueue {
    depth: Arc<AtomicUsize>,
    capacity: usize,
}

impl MigrationQueue {
    fn new(capacity: usize) -> Self {
        MigrationQueue {
            depth: Arc::new(AtomicUsize::new(0)),
            capacity,
        }
    }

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

    fn migrate_all(&self, source: &MigrationQueue) -> usize {
        let target_depth = self.depth.load(Ordering::Acquire);
        if target_depth >= self.capacity {
            return 0;
        }

        let mut migrated = 0;
        loop {
            let current_target = self.depth.load(Ordering::Acquire);
            if current_target >= self.capacity {
                break;
            }

            if source.try_drain_one().is_err() {
                break;
            }

            if self.try_append().is_err() {
                source.push(1);
                break;
            }
            migrated += 1;
        }
        migrated
    }
}

#[test]
fn loom_queue_full_migration_happy() {
    let source = MigrationQueue::new(10);
    let target = MigrationQueue::new(10);

    assert!(source.try_append().is_ok());
    assert!(source.try_append().is_ok());
    assert!(source.try_append().is_ok());

    for _ in 0..3 {
        assert!(source.try_drain_one().is_ok());
        assert!(target.try_append().is_ok());
    }

    assert_eq!(source.get_depth(), 0);
    assert_eq!(target.get_depth(), 3);
}

#[test]
fn loom_queue_full_migration_rejects() {
    let source = MigrationQueue::new(10);
    let target = MigrationQueue::new(1);

    assert!(source.try_append().is_ok());
    assert!(source.try_append().is_ok());

    assert!(target.try_append().is_ok());

    let migrated = target.migrate_all(&source);
    assert_eq!(
        migrated, 0,
        "migration should be rejected when target is full"
    );

    assert_eq!(source.get_depth(), 2, "source items should be preserved");
    assert_eq!(target.get_depth(), 1, "target should be unchanged");
}

#[test]
fn loom_queue_full_migration_concurrent() {
    loom::model(|| {
        let source = Arc::new(MigrationQueue::new(10));
        let target = Arc::new(MigrationQueue::new(5));

        for _ in 0..5 {
            assert!(source.try_append().is_ok());
        }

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

        assert!(
            target.get_depth() <= target.capacity,
            "target queue exceeded capacity"
        );
        assert_eq!(target.get_depth(), migrated + added, "depth mismatch");
    });
}

#[test]
fn loom_queue_full_migration_model() {
    loom::model(|| {
        let source = Arc::new(MigrationQueue::new(10));
        let target = Arc::new(MigrationQueue::new(4));

        let filled = (0..6).filter(|_| source.try_append().is_ok()).count();
        assert_eq!(filled, 6, "source fill must be accepted");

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
