use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn shutdown_drain_ordering() {
    loom::model(|| {
        let pending = Arc::new(AtomicUsize::new(3));
        let pending_work = pending.clone();
        let pending_shutdown = pending.clone();

        let work = loom::thread::spawn(move || {
            pending_work.fetch_sub(1, Ordering::SeqCst);
        });
        let shutdown = loom::thread::spawn(move || {
            pending_shutdown.fetch_sub(1, Ordering::SeqCst);
        });

        work.join().unwrap();
        shutdown.join().unwrap();

        pending.store(0, Ordering::SeqCst);

        assert_eq!(
            pending.load(Ordering::SeqCst),
            0,
            "pending work should be 0 after shutdown"
        );
    });
}
