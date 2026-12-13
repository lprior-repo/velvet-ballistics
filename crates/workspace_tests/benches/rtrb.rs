#![allow(missing_docs)]

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use rtrb::{Consumer, Producer, RingBuffer};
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
struct TraceEvent(u64);

type TraceProducer = Producer<TraceEvent>;
type TraceConsumer = Consumer<TraceEvent>;

fn empty_ringbuffer_128() -> (TraceProducer, TraceConsumer) {
    RingBuffer::new(128)
}

fn ringbuffer_100_items() -> (TraceProducer, TraceConsumer) {
    let (mut prod, cons) = RingBuffer::new(128);
    let mut i = 0u64;
    while i < 100 {
        if let Ok(()) = prod.push(TraceEvent(i)) {
            i = i.saturating_add(1);
        }
    }
    (prod, cons)
}

fn ringbuffer_50_items() -> (TraceProducer, TraceConsumer) {
    let (mut prod, cons) = RingBuffer::new(128);
    let mut i = 0u64;
    while i < 50 {
        if let Ok(()) = prod.push(TraceEvent(i)) {
            i = i.saturating_add(1);
        }
    }
    (prod, cons)
}

fn ringbuffer_full() -> (TraceProducer, TraceConsumer) {
    let (mut prod, cons) = RingBuffer::new(128);
    let mut i = 0u64;
    while i < 128 {
        if let Ok(()) = prod.push(TraceEvent(i)) {
            i = i.saturating_add(1);
        }
    }
    (prod, cons)
}

fn ringbuffer_1000_items() -> (TraceProducer, TraceConsumer) {
    let (mut prod, cons) = RingBuffer::new(1024);
    let mut i = 0u64;
    while i < 1000 {
        if let Ok(()) = prod.push(TraceEvent(i)) {
            i = i.saturating_add(1);
        }
    }
    (prod, cons)
}

fn bench_rtrb(c: &mut Criterion) {
    let mut group = c.benchmark_group("rtrb");

    {
        let fixture_bytes = 1usize;
        group.throughput(Throughput::Elements(1));
        group.bench_function(
            metadata(
                "rtrb_push_1",
                fixture_bytes,
                "fixture=rtrb_empty;surface=push",
            ),
            |b| {
                b.iter(|| {
                    let (mut prod, _cons) = empty_ringbuffer_128();
                    let item = TraceEvent(42);
                    let result = prod.push(item);
                    assert!(result.is_ok(), "push on empty rtrb buffer must succeed");
                    black_box(result)
                });
            },
        );
    }

    {
        let fixture_bytes = 100usize;
        group.throughput(Throughput::Elements(100));
        group.bench_function(
            metadata(
                "rtrb_pop_1",
                fixture_bytes,
                "fixture=rtrb_100_items;surface=pop",
            ),
            |b| {
                b.iter(|| {
                    let (_prod, mut cons) = ringbuffer_100_items();
                    let popped = cons.pop();
                    assert_eq!(
                        popped,
                        Ok(TraceEvent(0)),
                        "first popped item must be TraceEvent(0) — FIFO order"
                    );
                    black_box(popped)
                });
            },
        );
    }

    {
        let fixture_bytes = 1usize;
        group.bench_function(
            metadata(
                "rtrb_push_full_err",
                fixture_bytes,
                "fixture=rtrb_full;surface=push_full_err",
            ),
            |b| {
                b.iter(|| {
                    let (mut prod, _cons) = ringbuffer_full();
                    let item = TraceEvent(999);
                    let result = prod.push(item);
                    assert!(result.is_err(), "push on full rtrb buffer must return Err");
                    black_box(result)
                });
            },
        );
    }

    {
        let fixture_bytes = 100usize;
        group.bench_function(
            metadata(
                "rtrb_peek",
                fixture_bytes,
                "fixture=rtrb_100_items;surface=peek",
            ),
            |b| {
                b.iter(|| {
                    let (_prod, mut cons) = ringbuffer_100_items();
                    let peeked_value = {
                        let peeked = cons.peek();
                        assert!(peeked.is_ok(), "peek on non-empty buffer must return Ok");
                        peeked.map(|item_ref| item_ref.0)
                    };
                    assert_eq!(
                        peeked_value,
                        Ok(0),
                        "peeked item must be TraceEvent(0) — head of queue"
                    );
                    assert_eq!(
                        cons.pop(),
                        Ok(TraceEvent(0)),
                        "first pop after peek must still be TraceEvent(0)"
                    );
                    black_box(peeked_value)
                });
            },
        );
    }

    {
        let fixture_bytes = 50usize;
        group.bench_function(
            metadata(
                "rtrb_is_full_is_empty",
                fixture_bytes,
                "fixture=rtrb_50_items;surface=is_full_is_empty",
            ),
            |b| {
                b.iter(|| {
                    let (prod, cons) = ringbuffer_50_items();
                    assert!(!prod.is_full(), "50/128 buffer must NOT be full");
                    assert!(!cons.is_empty(), "50/128 buffer must NOT be empty");
                    black_box(cons)
                });
            },
        );
    }

    {
        let fixture_bytes = 1000usize;
        group.throughput(Throughput::Elements(1000));
        group.bench_function(
            metadata(
                "rtrb_fifo_1000",
                fixture_bytes,
                "fixture=rtrb_1000_items;surface=fifo_1000",
            ),
            |b| {
                b.iter(|| {
                    let (_prod, mut cons) = ringbuffer_1000_items();
                    let mut expected = 0u64;
                    let mut popped = 0u64;
                    while let Ok(item) = cons.pop() {
                        assert!(
                            item.0 >= expected || item.0 < 100,
                            "items must maintain circular FIFO order"
                        );
                        expected = item.0.saturating_add(1);
                        popped = popped.saturating_add(1);
                    }
                    assert_eq!(popped, 1000, "must process exactly 1000 items");
                    assert!(cons.is_empty(), "buffer must be empty after draining");
                    black_box(popped)
                });
            },
        );
    }

    group.finish();
}

criterion_group!(benches, bench_rtrb);
criterion_main!(benches);
