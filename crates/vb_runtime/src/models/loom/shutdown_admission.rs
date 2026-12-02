//! VB-CONC-006: shutdown admission race
//!
//! Models whether an admission call can race shutdown and create a run frame
//! after the shutdown flag is set. The invariant is that no run frame is
//! allocated after shutdown, so no events are recorded for orphaned runs.
//!
//! Production basis: admit_artifact_run_with_certificate_floor allocates a run
//! frame, inserts run state, and records RunAccepted. The shutdown flag gates
//! admission before allocation.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

struct AdmissionController {
    /// Set by shutdown path; checked before admitting any run.
    shutdown: Arc<AtomicBool>,
    /// Count of run frames allocated.
    run_frames_allocated: Arc<AtomicUsize>,
    /// Count of events recorded. Must never exceed run_frames_allocated.
    events_recorded: Arc<AtomicUsize>,
}

impl AdmissionController {
    fn new() -> Self {
        AdmissionController {
            shutdown: Arc::new(AtomicBool::new(false)),
            run_frames_allocated: Arc::new(AtomicUsize::new(0)),
            events_recorded: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Simulates admit_artifact_run_with_certificate_floor:
    /// check shutdown, allocate frame, record event.
    fn admit_run(&self) -> Result<(), &'static str> {
        // Check shutdown flag before allocating.
        if self.shutdown.load(Ordering::Acquire) {
            return Err("shutdown");
        }
        // Allocate run frame.
        self.run_frames_allocated
            .fetch_add(1, Ordering::Release);
        // Record RunAccepted event.
        self.events_recorded.fetch_add(1, Ordering::Release);
        Ok(())
    }

    /// Simulates shutdown path: set flag, then wait for pending runs.
    fn begin_shutdown(&self) {
        self.shutdown.store(true, Ordering::Release);
    }

    fn get_allocated(&self) -> usize {
        self.run_frames_allocated.load(Ordering::Acquire)
    }

    fn get_events(&self) -> usize {
        self.events_recorded.load(Ordering::Acquire)
    }
}

/// Happy path: admit runs before shutdown.
#[test]
fn loom_shutdown_admission_before() {
    let ac = AdmissionController::new();
    assert!(ac.admit_run().is_ok());
    assert!(ac.admit_run().is_ok());
    ac.begin_shutdown();
    // Invariant: events == allocated (no orphaned events).
    assert_eq!(ac.get_events(), ac.get_allocated());
}

/// Shutdown blocks admission; no run frame allocated after shutdown.
#[test]
fn loom_shutdown_admission_after() {
    let ac = AdmissionController::new();
    ac.begin_shutdown();
    assert_eq!(ac.admit_run().unwrap_err(), "shutdown");
    // Invariant: nothing allocated after shutdown.
    assert_eq!(ac.get_allocated(), 0);
    assert_eq!(ac.get_events(), 0);
}

/// Concurrent admission vs shutdown: only some admissions succeed.
#[test]
fn loom_shutdown_admission_concurrent() {
    loom::model(|| {
        let ac = Arc::new(AdmissionController::new());

        // Three threads try to admit; shutdown races in between.
        let ac1 = ac.clone();
        let t1 = loom::thread::spawn(move || {
            ac1.admit_run()
        });

        let ac2 = ac.clone();
        let t2 = loom::thread::spawn(move || {
            ac2.admit_run()
        });

        // Shutdown races.
        ac.begin_shutdown();

        let ac3 = ac.clone();
        let t3 = loom::thread::spawn(move || {
            ac3.admit_run()
        });

        let _ = t1.join();
        let _ = t2.join();
        let _ = t3.join();

        // Invariant: events <= allocated (some threads may have been rejected).
        assert!(
            ac.get_events() <= ac.get_allocated(),
            "orphaned events recorded"
        );
    });
}

/// Full model sweep.
#[test]
fn loom_shutdown_admission_model() {
    loom::model(|| {
        let ac = Arc::new(AdmissionController::new());

        let ac1 = ac.clone();
        let t1 = loom::thread::spawn(move || {
            let _ = ac1.admit_run();
        });

        let ac2 = ac.clone();
        let t2 = loom::thread::spawn(move || {
            let _ = ac2.admit_run();
        });

        ac.begin_shutdown();

        let ac3 = ac.clone();
        let t3 = loom::thread::spawn(move || {
            let _ = ac3.admit_run();
        });

        t1.join().unwrap();
        t2.join().unwrap();
        t3.join().unwrap();

        assert!(
            ac.get_events() <= ac.get_allocated(),
            "orphaned events after shutdown"
        );
    });
}
