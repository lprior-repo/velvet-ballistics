#![allow(missing_docs)]

use criterion::Criterion;
use std::hint::black_box;
use std::process;
use vb_core::ids::{RunId, StepIdx};
use vb_core::WorkflowDigest;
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
const WRITER_QUEUE_SEQ_CYCLE: usize = 64;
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
                    pending,
                    TRACE_RING_FULL_CAPACITY,
                    "full ring occupancy must stay bounded"
                );
                assert_eq!(dropped, rejected, "dropped counter must track rejections");
                black_box((accepted, pending, dropped))
            });
        },
    );

    group.finish();
}

fn journal_writer_queue_benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("journal_writer_queue");

    group.bench_function(
        super::metadata(
            "journal_writer_queue_enqueue",
            QUEUE_FIXTURE,
            "fixture=writer_queue;surface=enqueue;capacity=1024;batch=64",
        ),
        |b| {
            let (_dir, journal) = open_journal();
            let queue = build_queue(WRITER_QUEUE_CAPACITY, WRITER_QUEUE_BATCH);
            let run = RunId::new(GROUP_RUN);
            let mut enqueued = 0usize;
            super::checked_iter(b, "journal_writer_queue_enqueue", || {
                let seq =
                    u64::try_from(enqueued % WRITER_QUEUE_SEQ_CYCLE).unwrap_or(u64::MAX);
                let result = queue.enqueue_journaled(accepted_event(run, seq));
                assert!(result.is_ok(), "enqueue into non-full writer queue must succeed");
                enqueued = enqueued.saturating_add(1);
                if enqueued % WRITER_QUEUE_SEQ_CYCLE == 0 {
                    let report = match queue.drain_all(&journal) {
                        Ok(report) => report,
                        Err(error) => abort_bench("drain_all", &error),
                    };
                    assert_eq!(
                        report.drained,
                        WRITER_QUEUE_SEQ_CYCLE,
                        "drain must return the queued batch"
                    );
                }
                black_box((result.is_ok(), enqueued))
            });
        },
    );

    group.finish();
}

fn group_commit_benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("group_commit");

    for batch in GROUP_COMMIT_BATCHES {
        let (dir, journal) = open_journal();
        let queue = build_queue(GROUP_COMMIT_CAPACITY, batch);
        let run = RunId::new(GROUP_RUN);
        let bench_name = format!("group_commit_batch_{batch}");
        let extra = format!("fixture=group_commit;surface=flush_batch;batch={batch}");
        group.bench_function(
            super::metadata(&bench_name, QUEUE_FIXTURE, &extra),
            |b| {
                super::checked_iter(b, &bench_name, || {
                    let last_seq = u64::try_from(batch).unwrap_or(u64::MAX);
                    for seq in 0..last_seq {
                        let result = queue.enqueue_journaled(accepted_event(run, seq));
                        assert!(result.is_ok(), "group commit enqueue must succeed");
                    }
                    let report = match queue.flush_batch(&journal) {
                        Ok(report) => report,
                        Err(error) => abort_bench("flush_batch", &error),
                    };
                    assert_eq!(report.drained, batch, "flush must drain the whole batch");
                    assert_eq!(report.written, batch, "flush must write the whole batch");
                    black_box((report.drained, report.written))
                });
            },
        );
        drop(journal);
        verify_group_commit_readback(&dir, run, batch);
    }

    group.finish();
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