use criterion::Criterion;
use std::hint::black_box;
use std::process;
use vb_core::WorkflowDigest;
use vb_core::ids::{RunId, StepIdx};
use vb_runtime::{TraceEvent, TraceRing};
use vb_storage::{
    EventSeq, FjallJournal, JournalEvent, JournalWriterQueue, ReadOnlyJournal, StorageLimits,
};

const QUEUE_FIXTURE: &[u8] = b"velvet-ballistics-queues-bench";
const TRACE_RUN: u64 = 7;
const TRACE_RING_CAPACITY: usize = 1024;
const TRACE_RING_FULL_CAPACITY: usize = 256;
const WRITER_QUEUE_CAPACITY: usize = 1024;
const WRITER_QUEUE_BATCH: usize = 64;
const GROUP_RUN: u64 = 11;
const GROUP_COMMIT_CAPACITY: usize = 2048;
const GROUP_COMMIT_BATCHES: [usize; 3] = [1, 64, 1024];
const WORKFLOW_DIGEST: [u8; 32] = [0x11; 32];

fn abort_bench(context: &str, error: &dyn std::fmt::Debug) -> ! {
    eprintln!("bench setup failed: {context}: {error:?}");
    process::exit(1);
}

fn build_queue(capacity: usize, batch_size: usize) -> JournalWriterQueue {
    match JournalWriterQueue::new(capacity, batch_size, StorageLimits::DEFAULT) {
        Ok(queue) => queue,
        Err(error) => abort_bench("writer queue", &error),
    }
}

fn open_journal() -> (tempfile::TempDir, FjallJournal) {
    let dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(error) => abort_bench("tempdir", &error),
    };
    let journal = match FjallJournal::open(dir.path(), None) {
        Ok(journal) => journal,
        Err(error) => abort_bench("journal open", &error),
    };
    (dir, journal)
}

fn accepted_event(run: RunId, seq: u64) -> JournalEvent {
    JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(seq),
        workflow: WorkflowDigest::from_bytes(WORKFLOW_DIGEST),
    }
}

pub(super) fn benches(c: &mut Criterion) {
    trace_ring_benches(c);
    journal_writer_queue_benches(c);
    group_commit_benches(c);
}

fn trace_ring_benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("trace_ring");

    group.bench_function(
        super::metadata(
            "trace_ring_push",
            QUEUE_FIXTURE,
            "fixture=trace_ring;surface=trace_push;capacity=1024",
        ),
        |b| {
            let mut ring = TraceRing::new(TRACE_RING_CAPACITY);
            let run = RunId::new(TRACE_RUN);
            let mut pushed = 0usize;
            super::checked_iter(b, "trace_ring_push", || {
                let accepted = ring.push(TraceEvent::StepStarted {
                    run,
                    step: StepIdx::new(0),
                });
                pushed = pushed.saturating_add(1);
                let pending = ring.pending_len();
                if pushed >= ring.capacity() {
                    let drained = ring.drain();
                    assert_eq!(
                        drained.len(),
                        ring.capacity(),
                        "drain must return the full ring"
                    );
                    pushed = 0;
                }
                assert!(accepted, "push into non-full trace ring must succeed");
                black_box((accepted, pending))
            });
        },
    );

    group.bench_function(
        super::metadata(
            "trace_ring_full_reject",
            QUEUE_FIXTURE,
            "fixture=trace_ring;surface=ring_full_policy;capacity=256",
        ),
        |b| {
            let mut ring = TraceRing::new(TRACE_RING_FULL_CAPACITY);
            let run = RunId::new(TRACE_RUN);
            for _ in 0..TRACE_RING_FULL_CAPACITY {
                let accepted = ring.push(TraceEvent::RunSubmitted { run });
                assert!(accepted, "pre-fill push must succeed");
            }
            assert_eq!(
                ring.pending_len(),
                TRACE_RING_FULL_CAPACITY,
                "ring must be full after pre-fill"
            );
            let mut rejected = 0u64;
            super::checked_iter(b, "trace_ring_full_reject", || {
                let accepted = ring.push(TraceEvent::RunSubmitted { run });
                rejected = rejected.saturating_add(1);
                let pending = ring.pending_len();
                let dropped = ring.dropped();
                assert!(!accepted, "push into full trace ring must be rejected");
                assert_eq!(
                    pending, TRACE_RING_FULL_CAPACITY,
                    "full ring occupancy must stay bounded"
                );
                assert_eq!(dropped, rejected, "dropped counter must track rejections");
                black_box((accepted, pending, dropped))
            });
        },
    );

    group.finish();
}

#[path = "queue_timing.rs"]
mod queue_timing;
use queue_timing::{Timing, explicit_budget};

// These isolated operations must not inherit a mixed-workload default.
fn queue_budget() -> Option<u64> {
    let raw = match std::env::var(super::BENCH_LATENCY_BUDGET_ENV) {
        Ok(value) => Some(value),
        Err(std::env::VarError::NotPresent) => None,
        Err(err) => abort_bench(super::BENCH_LATENCY_BUDGET_ENV, &err),
    };
    explicit_budget(raw.as_deref())
        .unwrap_or_else(|err| abort_bench(super::BENCH_LATENCY_BUDGET_ENV, &err))
}

fn checked_total(name: &str, timing: Timing, budget: Option<u64>) -> std::time::Duration {
    if let Some(micros) = budget {
        super::assert_latency_within_budget(name, timing.maximum(), micros);
        super::report_latency_budget_success(name, timing.maximum(), micros);
    }
    timing.total()
}

fn measure_enqueues(iterations: u64) -> Timing {
    let mut timing = Timing::default();
    for _ in 0..iterations {
        let queue = build_queue(WRITER_QUEUE_CAPACITY, WRITER_QUEUE_BATCH);
        let event = black_box(accepted_event(RunId::new(GROUP_RUN), 0));
        let start = std::time::Instant::now();
        let result = queue.enqueue_journaled(event);
        timing.record(start.elapsed());
        if let Err(err) = result {
            abort_bench("writer queue enqueue", &err);
        }
    }
    timing
}

fn journal_writer_queue_benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("journal_writer_queue");
    let name = "journal_writer_queue_enqueue";
    group.bench_function(
        super::metadata(
            name,
            QUEUE_FIXTURE,
            "fixture=writer_queue;surface=enqueue;capacity=1024;batch=64",
        ),
        |b| {
            let budget = queue_budget();
            b.iter_custom(|n| checked_total(name, measure_enqueues(n), budget));
        },
    );
    group.finish();
}

fn group_commit_benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("group_commit");

    for batch in GROUP_COMMIT_BATCHES {
        let bench_name = format!("group_commit_batch_{batch}");
        let extra = format!("fixture=group_commit;surface=flush_batch;batch={batch}");
        group.bench_function(super::metadata(&bench_name, QUEUE_FIXTURE, &extra), |b| {
            let budget = queue_budget();
            b.iter_custom(|n| checked_total(&bench_name, measure_commits(n, batch), budget));
        });
    }

    group.finish();
}

fn measure_commits(mut iterations: u64, batch: usize) -> Timing {
    let mut timing = Timing::default();
    let queue = build_queue(GROUP_COMMIT_CAPACITY, batch);
    let width = u64::try_from(batch).unwrap_or_else(|err| abort_bench("batch width", &err));
    let limit = 16_384_u64.checked_div(width).unwrap_or_default().max(1);
    while iterations > 0 {
        let (dir, journal) = open_journal();
        let count = iterations.min(limit);
        for id in 1..=count {
            for seq in 0..width {
                if let Err(err) = queue.enqueue_journaled(accepted_event(RunId::new(id), seq)) {
                    abort_bench("group commit enqueue", &err);
                }
            }
            let start = std::time::Instant::now();
            let report = queue.flush_batch(black_box(&journal));
            timing.record(start.elapsed());
            let report = report.unwrap_or_else(|err| abort_bench("flush_batch", &err));
            assert_eq!((report.drained, report.written), (batch, batch));
        }
        drop(journal);
        verify_group_commit_readback(&dir, RunId::new(count), batch);
        iterations = iterations.saturating_sub(count);
    }
    timing
}

fn verify_group_commit_readback(dir: &tempfile::TempDir, run: RunId, expected: usize) {
    let view = match ReadOnlyJournal::open_inspect_view(dir.path()) {
        Ok(view) => view,
        Err(error) => abort_bench("read-only open", &error),
    };
    let events = match view.events_for_run(run) {
        Ok(events) => events,
        Err(error) => abort_bench("read-back replay", &error),
    };
    assert_eq!(
        events.len(),
        expected,
        "journal must contain every committed batch event"
    );
}
