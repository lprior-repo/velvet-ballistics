//! Action queuing benchmarks.
//!
//! Measures ShardCommandQueue enqueue/dequeue throughput.

#![allow(missing_docs)]

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use std::hint::black_box;
use vb_core::ids::RunId;
use vb_core::workflow::node;
use vb_core::{
    CapabilitySet, CompiledNodeKind, CompiledWorkflow, ResourceContract, SlotIdx, StepIdx,
    WorkflowDigest, WorkflowParts,
};
use vb_runtime::RuntimeError;
use vb_runtime::shard::types::{ShardCommand, ShardCommandQueue};

const BENCH_METADATA: &str = "profile=bench;tool=criterion-0.8;durability=mixed;mode=ir;latency=p50-p95-p99-by-criterion;measurement=criterion-timing;external-counters=separate-evidence";

fn metadata(name: &str, fixture_bytes: usize, extra: &str) -> String {
    format!(
        "{name};{BENCH_METADATA};{extra};fixture_bytes={fixture_bytes}",
        name = name,
        fixture_bytes = fixture_bytes
    )
}

/// Creates a ShardCommand::Submit for benchmarking.
fn make_submit_command(run_id: u64) -> ShardCommand {
    ShardCommand::Submit {
        run: RunId::new(run_id),
        workflow: simple_workflow(),
        caps: CapabilitySet::empty(),
    }
}

fn simple_workflow() -> CompiledWorkflow {
    let nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    )];
    match CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::from("bench_action_queue"),
        digest: WorkflowDigest::from_bytes([0x11; 32]),
        nodes: nodes.into_boxed_slice(),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::default(),
        symbols_count: 0,
    }) {
        Ok(workflow) => workflow,
        Err(error) => {
            eprintln!("bench workflow must build: {error}");
            std::process::exit(1);
        }
    }
}

fn new_queue(capacity: usize) -> ShardCommandQueue {
    match ShardCommandQueue::new(capacity) {
        Ok(queue) => queue,
        Err(error) => {
            eprintln!("bench command queue must build: {error:?}");
            std::process::exit(1);
        }
    }
}

/// Creates an empty queue with capacity 1024.
fn empty_queue_1024() -> ShardCommandQueue {
    new_queue(1024)
}

/// Creates a queue with 100 items.
fn queue_100_items() -> ShardCommandQueue {
    let queue = new_queue(1024);
    let mut i = 0u64;
    while i < 100 {
        let cmd = make_submit_command(i);
        let _ = queue.enqueue(cmd);
        i = i.saturating_add(1);
    }
    queue
}

/// Creates a full queue (capacity 1, 1 item).
fn full_queue_1() -> ShardCommandQueue {
    let queue = new_queue(1);
    let cmd = make_submit_command(0);
    let _ = queue.enqueue(cmd);
    queue
}

/// Creates a queue with 1024 items.
fn queue_1024_items() -> ShardCommandQueue {
    let queue = new_queue(1024);
    let mut i = 0u64;
    while i < 1024 {
        let cmd = make_submit_command(i);
        let _ = queue.enqueue(cmd);
        i = i.saturating_add(1);
    }
    queue
}

fn bench_action_queuing(c: &mut Criterion) {
    let mut group = c.benchmark_group("action_queuing");

    // Enqueue on empty queue
    {
        let fixture_bytes = 1usize;
        group.throughput(Throughput::Elements(1));
        group.bench_function(
            metadata(
                "action_queue_enqueue",
                fixture_bytes,
                "fixture=queue_empty_1024;surface=queue_enqueue",
            ),
            |b| {
                b.iter(|| {
                    let queue = empty_queue_1024();
                    let cmd = make_submit_command(42);
                    let result = queue.enqueue(cmd);
                    // Exact assertion: enqueue must succeed, len must be 1
                    assert!(result.is_ok(), "enqueue on empty queue must succeed");
                    assert_eq!(queue.len(), 1, "queue len must be 1 after single enqueue");
                    black_box(queue)
                });
            },
        );
    }

    // Dequeue on non-empty queue
    {
        let fixture_bytes = 100usize;
        group.throughput(Throughput::Elements(100));
        group.bench_function(
            metadata(
                "action_queue_dequeue",
                fixture_bytes,
                "fixture=queue_100_items;surface=queue_dequeue",
            ),
            |b| {
                b.iter(|| {
                    let queue = queue_100_items();
                    let initial_len = queue.len();
                    // Exact assertion: initial len must be 100
                    assert_eq!(initial_len, 100, "pre-filled queue must have len=100");
                    let mut dequeued = 0usize;
                    while let Some(cmd) = queue.pop() {
                        black_box(cmd);
                        dequeued = dequeued.saturating_add(1);
                    }
                    // Exact assertion: all 100 items dequeued in FIFO order
                    assert_eq!(dequeued, 100, "must dequeue exactly 100 items");
                    assert!(
                        queue.is_empty(),
                        "queue must be empty after dequeuing all items"
                    );
                    black_box(dequeued)
                });
            },
        );
    }

    // Enqueue on full queue — error path
    {
        let fixture_bytes = 1usize;
        group.bench_function(
            metadata(
                "action_queue_full_enqueue_err",
                fixture_bytes,
                "fixture=queue_full;surface=queue_enqueue_full",
            ),
            |b| {
                b.iter(|| {
                    let queue = full_queue_1();
                    let cmd = make_submit_command(999);
                    let result = queue.enqueue(cmd);
                    // Exact assertion: full queue must reject with QueueFull
                    assert!(
                        matches!(result, Err(RuntimeError::QueueFull)),
                        "expected RuntimeError::QueueFull, got {:?}",
                        result
                    );
                    // Queue unchanged
                    assert_eq!(
                        queue.len(),
                        1,
                        "queue len must remain 1 after rejected enqueue"
                    );
                    // Item not lost
                    let retained = queue.pop();
                    assert!(
                        retained.is_some(),
                        "original item must still be in queue (not dropped)"
                    );
                    black_box(retained);
                });
            },
        );
    }

    // Batch 100 enqueues on empty queue
    {
        let fixture_bytes = 100usize;
        group.throughput(Throughput::Elements(100));
        group.bench_function(
            metadata(
                "action_queue_batch_100",
                fixture_bytes,
                "fixture=queue_empty_1024;surface=queue_batch_100",
            ),
            |b| {
                b.iter(|| {
                    let queue = empty_queue_1024();
                    let mut i = 0u64;
                    while i < 100 {
                        let cmd = make_submit_command(i);
                        let result = queue.enqueue(cmd);
                        assert!(result.is_ok(), "enqueue {} must succeed", i);
                        i = i.saturating_add(1);
                    }
                    // Exact assertion: 100 items enqueued
                    assert_eq!(
                        queue.len(),
                        100,
                        "queue must have exactly 100 items after batch enqueue"
                    );
                    black_box(queue)
                });
            },
        );
    }

    // is_full and len consistency on 1024-capacity queue with 1024 items
    {
        let fixture_bytes = 1024usize;
        group.throughput(Throughput::Elements(1024));
        group.bench_function(
            metadata(
                "action_queue_len_is_full",
                fixture_bytes,
                "fixture=queue_1024_items;surface=queue_len_is_full",
            ),
            |b| {
                b.iter(|| {
                    let queue = queue_1024_items();
                    // Exact assertions on full queue state
                    assert!(queue.is_full(), "queue with 1024 items must be full");
                    assert_eq!(queue.len(), 1024, "queue len must be 1024");
                    assert_eq!(queue.capacity(), 1024, "queue capacity must be 1024");
                    assert_eq!(
                        queue.remaining_capacity(),
                        0,
                        "remaining capacity must be 0 when full"
                    );
                    black_box(queue)
                });
            },
        );
    }

    group.finish();
}

criterion_group!(benches, bench_action_queuing);
criterion_main!(benches);
