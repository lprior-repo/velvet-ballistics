use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

struct AdmissionController {
    shutdown: Arc<AtomicBool>,
    run_frames_allocated: Arc<AtomicUsize>,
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

    fn admit_run(&self) -> Result<(), &'static str> {
        if self.shutdown.load(Ordering::Acquire) {
            return Err("shutdown");
        }
        self.run_frames_allocated.fetch_add(1, Ordering::Release);
        self.events_recorded.fetch_add(1, Ordering::Release);
        Ok(())
    }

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

#[test]
fn loom_shutdown_admission_before() {
    let ac = AdmissionController::new();
    assert!(ac.admit_run().is_ok());
    assert!(ac.admit_run().is_ok());
    ac.begin_shutdown();
    assert_eq!(ac.get_events(), ac.get_allocated());
}

#[test]
fn loom_shutdown_admission_after() {
    let ac = AdmissionController::new();
    ac.begin_shutdown();
    assert_eq!(ac.admit_run().unwrap_err(), "shutdown");
    assert_eq!(ac.get_allocated(), 0);
    assert_eq!(ac.get_events(), 0);
}

#[test]
fn loom_shutdown_admission_concurrent() {
    loom::model(|| {
        let ac = Arc::new(AdmissionController::new());

        let ac1 = ac.clone();
        let t1 = loom::thread::spawn(move || ac1.admit_run());

        let ac2 = ac.clone();
        let t2 = loom::thread::spawn(move || ac2.admit_run());

        ac.begin_shutdown();

        let ac3 = ac.clone();
        let t3 = loom::thread::spawn(move || ac3.admit_run());

        let _ = t1.join();
        let _ = t2.join();
        let _ = t3.join();

        assert!(
            ac.get_events() <= ac.get_allocated(),
            "orphaned events recorded"
        );
    });
}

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
