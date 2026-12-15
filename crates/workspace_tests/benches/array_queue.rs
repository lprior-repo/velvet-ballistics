#![allow(missing_docs)]

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use crossbeam_queue::ArrayQueue;
use std::hint::black_box;

const BENCH_METADATA: &str = "profile=bench;tool=criterion-0.8;durability=mixed;mode=ir;latency=p50-p95-p99-by-criterion;measurement=criterion-timing;external-counters=separate-evidence";

fn metadata(name: &str, fixture_bytes: usize, extra: &str) -> String {
    format!(
        "{name};{BENCH_METADATA};{extra};fixture_bytes={fixture_bytes}",
        name = name,
        fixture_bytes = fixture_bytes
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct QueueItem(u64);

fn bench_array_queue(c: &mut Criterion) {
    let mut group = c.benchmark_group("array_queue");

    {
        let fixture_bytes = 1usize;
        group.throughput(Throughput::Elements(1));
        group.bench_function(
            metadata(
                "array_queue_push_1",
                fixture_bytes,
                "fixture=aq_empty_1024;surface=push",
            ),
            |b| {
                b.iter(|| {
                    let queue = ArrayQueue::new(1024);
                    let item = QueueItem(42);
                    let result = queue.push(item);
                    assert!(result.is_ok(), "push on empty ArrayQueue must succeed");
                    assert_eq!(queue.len(), 1, "queue len must be 1 after push");
                    black_box(queue)
                });
            },
        );
    }

    {
        let fixture_bytes = 100usize;
        group.throughput(Throughput::Elements(100));
        group.bench_function(
            metadata(
                "array_queue_pop_1",
                fixture_bytes,
                "fixture=aq_100_items;surface=pop",
            ),
            |b| {
                b.iter(|| {
                    let queue = ArrayQueue::new(1024);
                    let mut i = 0u64;
                    while i < 100 {
                        assert!(queue.push(QueueItem(i)).is_ok());
                        i = i.saturating_add(1);
                    }
                    let popped = queue.pop();
                    assert_eq!(
                        popped,
                        Some(QueueItem(0)),
                        "first popped item must be QueueItem(0) — FIFO order"
                    );
                    assert_eq!(queue.len(), 99, "queue len must be 99 after one pop");
                    black_box(popped)
                });
            },
        );
    }

    {
        let fixture_bytes = 1usize;
        group.bench_function(
            metadata(
                "array_queue_push_full_err",
                fixture_bytes,
                "fixture=aq_full_1;surface=push_full_err",
            ),
            |b| {
                b.iter(|| {
                    let queue = ArrayQueue::new(1);
                    assert!(queue.push(QueueItem(0)).is_ok());
                    assert!(
                        queue.is_full(),
                        "queue with 1 item and capacity 1 must be full"
                    );
                    let item = QueueItem(999);
                    let result = queue.push(item);
                    assert_eq!(
                        result,
                        Err(QueueItem(999)),
                        "push on full ArrayQueue must return Err with the rejected item"
                    );
                    assert_eq!(
                        queue.len(),
                        1,
                        "queue must still contain 1 item after rejected push"
                    );
                    let original = queue.pop();
                    assert_eq!(
                        original,
                        Some(QueueItem(0)),
                        "original item QueueItem(0) must still be in queue"
                    );
                    black_box(result)
                });
            },
        );
    }

    {
        let fixture_bytes = 1024usize;
        group.throughput(Throughput::Elements(1024));
        group.bench_function(
            metadata(
                "array_queue_capacity_1024",
                fixture_bytes,
                "fixture=aq_empty_1024;surface=push_capacity_boundary",
            ),
            |b| {
                b.iter(|| {
                    let queue = ArrayQueue::new(1024);
                    let mut i = 0u64;
                    while i < 1024 {
                        let result = queue.push(QueueItem(i));
                        assert!(result.is_ok(), "push {} must succeed (within capacity)", i);
                        i = i.saturating_add(1);
                    }
                    assert_eq!(queue.len(), 1024, "queue must have exactly 1024 items");
                    assert!(queue.is_full(), "queue must be full after 1024 pushes");
                    let overflow = queue.push(QueueItem(9999));
                    assert!(overflow.is_err(), "1025th push must fail");
                    black_box(queue)
                });
            },
        );
    }

    {
        let fixture_bytes = 512usize;
        group.bench_function(
            metadata(
                "array_queue_is_full_len",
                fixture_bytes,
                "fixture=aq_512_items;surface=is_full_len",
            ),
            |b| {
                b.iter(|| {
                    let queue = ArrayQueue::new(1024);
                    let mut i = 0u64;
                    while i < 512 {
                        assert!(queue.push(QueueItem(i)).is_ok());
                        i = i.saturating_add(1);
                    }
                    assert!(!queue.is_full(), "512/1024 queue must NOT be full");
                    assert_eq!(queue.len(), 512, "queue len must be 512");
                    assert_eq!(queue.capacity(), 1024, "queue capacity must be 1024");
                    assert_eq!(
                        queue.len(),
                        queue.capacity() / 2,
                        "len must be exactly half of capacity"
                    );
                    black_box(queue)
                });
            },
        );
    }

    {
        let fixture_bytes = 1000usize;
        group.throughput(Throughput::Elements(1000));
        group.bench_function(
            metadata(
                "array_queue_fifo_1000",
                fixture_bytes,
                "fixture=aq_1000_items;surface=fifo_1000",
            ),
            |b| {
                b.iter(|| {
                    let queue = ArrayQueue::new(1024);
                    let mut i = 0u64;
                    while i < 1000 {
                        assert!(queue.push(QueueItem(i)).is_ok());
                        i = i.saturating_add(1);
                    }
                    let mut expected = 0u64;
                    let mut popped = 0u64;
                    while let Some(item) = queue.pop() {
                        assert_eq!(
                            item.0, expected,
                            "popped item {} must equal expected {} — FIFO violation",
                            item.0, expected
                        );
                        expected = expected.saturating_add(1);
                        popped = popped.saturating_add(1);
                    }
                    assert_eq!(popped, 1000, "must pop exactly 1000 items");
                    assert!(queue.is_empty(), "queue must be empty after draining");
                    black_box(popped)
                });
            },
        );
    }

    group.finish();
}

criterion_group!(benches, bench_array_queue);
criterion_main!(benches);
