#![allow(missing_docs)]

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use std::hint::black_box;
use std::time::{Duration, Instant};
use vb_core::ids::RunId;
use vb_runtime::shard::timer_wheel::TimerWheel;
use vb_runtime::shard::types::PendingTimerKind;

const BENCH_METADATA: &str = "profile=bench;tool=criterion-0.8;durability=mixed;mode=ir;latency=p50-p95-p99-by-criterion;measurement=criterion-timing;external-counters=separate-evidence";

fn metadata(name: &str, fixture_bytes: usize, extra: &str) -> String {
    format!(
        "{name};{BENCH_METADATA};{extra};fixture_bytes={fixture_bytes}",
        name = name,
        fixture_bytes = fixture_bytes
    )
}

fn empty_wheel() -> TimerWheel {
    TimerWheel::new()
}

fn wheel_1_expired(now: Instant) -> TimerWheel {
    let mut wheel = TimerWheel::new();
    let deadline = now.checked_sub(Duration::from_millis(10)).unwrap_or(now);
    assert_eq!(
        wheel.insert(RunId::new(1), deadline, PendingTimerKind::Wait),
        Ok(())
    );
    wheel
}

fn wheel_10_expired(now: Instant) -> TimerWheel {
    let mut wheel = TimerWheel::new();
    let deadline = now.checked_sub(Duration::from_millis(10)).unwrap_or(now);
    let mut i = 0u64;
    while i < 10 {
        assert_eq!(
            wheel.insert(RunId::new(i), deadline, PendingTimerKind::Wait),
            Ok(())
        );
        i = i.saturating_add(1);
    }
    wheel
}

fn wheel_100_mixed(now: Instant) -> TimerWheel {
    let mut wheel = TimerWheel::new();
    let expired_deadline = now.checked_sub(Duration::from_millis(10)).unwrap_or(now);
    let future_deadline = now.checked_add(Duration::from_millis(100)).unwrap_or(now);
    let mut i = 0u64;
    while i < 90 {
        assert_eq!(
            wheel.insert(RunId::new(i), expired_deadline, PendingTimerKind::Wait),
            Ok(())
        );
        i = i.saturating_add(1);
    }
    while i < 100 {
        assert_eq!(
            wheel.insert(RunId::new(i), future_deadline, PendingTimerKind::Wait),
            Ok(())
        );
        i = i.saturating_add(1);
    }
    wheel
}

fn wheel_10(now: Instant) -> TimerWheel {
    let mut wheel = TimerWheel::new();
    let future_deadline = now.checked_add(Duration::from_millis(100)).unwrap_or(now);
    let mut i = 0u64;
    while i < 10 {
        assert_eq!(
            wheel.insert(RunId::new(i), future_deadline, PendingTimerKind::Wait),
            Ok(())
        );
        i = i.saturating_add(1);
    }
    wheel
}

fn bench_timer_wheel_tick(c: &mut Criterion) {
    let now = Instant::now();

    let mut group = c.benchmark_group("timer_wheel_tick");

    {
        let fixture_bytes = 0usize;
        group.throughput(Throughput::Elements(0));
        group.bench_function(
            metadata(
                "timer_wheel_fire_empty",
                fixture_bytes,
                "fixture=wheel_empty;surface=fire_expired",
            ),
            |b| {
                b.iter(|| {
                    let mut wheel = empty_wheel();
                    let fired = wheel.fire_expired(now);
                    assert_eq!(
                        fired.len(),
                        0,
                        "fire_expired on empty wheel must return 0 entries"
                    );
                    assert!(wheel.is_empty(), "wheel must be empty after firing");
                    black_box(fired)
                });
            },
        );
    }

    {
        let fixture_bytes = 1usize;
        group.throughput(Throughput::Elements(1));
        group.bench_function(
            metadata(
                "timer_wheel_fire_1_expired",
                fixture_bytes,
                "fixture=wheel_1_expired;surface=fire_expired",
            ),
            |b| {
                b.iter(|| {
                    let mut wheel = wheel_1_expired(now);
                    let fired = wheel.fire_expired(now);
                    assert_eq!(fired.len(), 1, "fire_expired must return exactly 1 entry");
                    assert_eq!(
                        fired.first().map(|entry| entry.run),
                        Some(RunId::new(1)),
                        "fired timer must have run_id=1"
                    );
                    assert!(
                        wheel.is_empty(),
                        "wheel must be empty after firing only timer"
                    );
                    black_box(fired)
                });
            },
        );
    }

    {
        let fixture_bytes = 10usize;
        group.throughput(Throughput::Elements(10));
        group.bench_function(
            metadata(
                "timer_wheel_fire_10_expired",
                fixture_bytes,
                "fixture=wheel_10_expired;surface=fire_expired",
            ),
            |b| {
                b.iter(|| {
                    let mut wheel = wheel_10_expired(now);
                    let fired = wheel.fire_expired(now);
                    assert_eq!(
                        fired.len(),
                        10,
                        "fire_expired must return exactly 10 entries"
                    );
                    assert!(
                        wheel.is_empty(),
                        "wheel must be empty after firing all 10 timers"
                    );
                    black_box(fired)
                });
            },
        );
    }

    {
        let fixture_bytes = 100usize;
        group.throughput(Throughput::Elements(100));
        group.bench_function(
            metadata(
                "timer_wheel_fire_90_of_100",
                fixture_bytes,
                "fixture=wheel_100_mixed;surface=fire_expired",
            ),
            |b| {
                b.iter(|| {
                    let mut wheel = wheel_100_mixed(now);
                    let fired = wheel.fire_expired(now);
                    assert_eq!(
                        fired.len(),
                        90,
                        "fire_expired must return exactly 90 expired entries"
                    );
                    assert_eq!(
                        wheel.next_deadline().map(|_| ()),
                        Some(()),
                        "10 future timers must remain with a deadline"
                    );
                    black_box(fired)
                });
            },
        );
    }

    {
        let fixture_bytes = 100usize;
        group.bench_function(
            metadata(
                "timer_wheel_cancel_1",
                fixture_bytes,
                "fixture=wheel_100_mixed;surface=cancel",
            ),
            |b| {
                b.iter(|| {
                    let mut wheel = wheel_100_mixed(now);
                    let cancelled = wheel.cancel(RunId::new(50));
                    assert!(cancelled, "cancel of existing timer 50 must return true");
                    let fired = wheel.fire_expired(now);
                    assert!(
                        fired.iter().all(|e| e.run != RunId::new(50)),
                        "cancelled timer 50 must not appear in fired list"
                    );
                    assert_eq!(
                        wheel.next_deadline().map(|_| ()),
                        Some(()),
                        "10 remaining timers must have a deadline"
                    );
                    black_box(cancelled)
                });
            },
        );
    }

    {
        let fixture_bytes = 10usize;
        group.bench_function(
            metadata(
                "timer_wheel_next_deadline",
                fixture_bytes,
                "fixture=wheel_10;surface=next_deadline",
            ),
            |b| {
                b.iter(|| {
                    let wheel = wheel_10(now);
                    let deadline = wheel.next_deadline();
                    assert!(
                        matches!(deadline, Some(d) if d > now),
                        "wheel with 10 timers must have a future next deadline"
                    );
                    black_box(deadline)
                });
            },
        );
    }

    {
        let fixture_bytes = 100usize;
        group.throughput(Throughput::Elements(100));
        group.bench_function(
            metadata(
                "timer_wheel_insert_100",
                fixture_bytes,
                "fixture=wheel_empty;surface=insert_100",
            ),
            |b| {
                b.iter(|| {
                    let mut wheel = empty_wheel();
                    let future_deadline =
                        now.checked_add(Duration::from_millis(100)).unwrap_or(now);
                    let mut i = 0u64;
                    while i < 100 {
                        assert_eq!(
                            wheel.insert(RunId::new(i), future_deadline, PendingTimerKind::Wait),
                            Ok(())
                        );
                        i = i.saturating_add(1);
                    }
                    assert_eq!(
                        wheel.next_deadline().map(|_| ()),
                        Some(()),
                        "wheel must have deadline after 100 inserts"
                    );
                    black_box(wheel)
                });
            },
        );
    }

    group.finish();
}

criterion_group!(benches, bench_timer_wheel_tick);
criterion_main!(benches);
