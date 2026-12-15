#![forbid(unsafe_code)]

#[path = "support/dst.rs"]
mod dst;

use std::time::{Duration, Instant};

use vb_runtime::shard::RunId;
use vb_runtime::shard::timer_wheel::{TimerEntry, TimerWheel};
use vb_runtime::shard::types::PendingTimerKind;

const RUNS: u32 = 8;
const STEPS: u32 = 256;
const DELAYS: u32 = 8;

// The wheel requires Instants. Only offsets from one opaque origin affect the schedule.
fn after(now: Instant, ticks: u32) -> Instant {
    let deadline = now.checked_add(Duration::from_millis(u64::from(ticks)));
    assert!(deadline.is_some(), "virtual clock range exhausted");
    deadline.unwrap_or(now)
}

#[test]
fn virtual_time_matches_insertion_order_log() {
    dst::campaign(|sim| {
        let seed = sim.seed();
        let mut now = Instant::now();
        let mut wheel = TimerWheel::new();
        let mut live = Vec::<TimerEntry>::new();
        for step in 0..=STEPS {
            let run = RunId::new(u64::from(sim.choose(RUNS)));
            // Force a final drain beyond the largest pending offset.
            let op = if step == STEPS { 5 } else { sim.choose(5) };
            match op {
                0 | 1 => {
                    let deadline = after(now, sim.choose(DELAYS));
                    let kind = if op == 0 {
                        PendingTimerKind::Wait
                    } else {
                        PendingTimerKind::Ask
                    };
                    let generation = live
                        .iter()
                        .find(|entry| entry.run == run)
                        .map_or(1, |entry| entry.generation.saturating_add(1));
                    live.retain(|entry| entry.run != run);
                    live.push(TimerEntry {
                        run,
                        deadline,
                        kind,
                        generation,
                    });
                    assert_eq!(
                        wheel.insert(run, deadline, kind),
                        Ok(()),
                        "seed={seed} step={step}"
                    );
                }
                2 => {
                    let previous = live.len();
                    live.retain(|entry| entry.run != run);
                    assert_eq!(
                        wheel.cancel(run),
                        previous != live.len(),
                        "seed={seed} step={step}"
                    );
                }
                3 => now = after(now, sim.choose(DELAYS)),
                _ => {
                    if step == STEPS {
                        now = after(now, DELAYS);
                    }
                    // A stable sort preserves insertion order for shared deadlines.
                    let mut due: Vec<_> = live
                        .iter()
                        .copied()
                        .filter(|entry| entry.deadline <= now)
                        .collect();
                    due.sort_by_key(|entry| entry.deadline);
                    live.retain(|entry| entry.deadline > now);
                    assert_eq!(wheel.fire_expired(now), due, "seed={seed} step={step}");
                }
            }
            check_state(&wheel, &live, seed, step);
        }
        assert!(wheel.is_empty(), "seed={seed} after final drain");
    });
}

fn check_state(wheel: &TimerWheel, live: &[TimerEntry], seed: u64, step: u32) {
    assert_eq!(wheel.len(), live.len(), "seed={seed} step={step}");
    assert_eq!(wheel.is_empty(), live.is_empty(), "seed={seed} step={step}");
    let next = live.iter().map(|entry| entry.deadline).min();
    assert_eq!(wheel.next_deadline(), next, "seed={seed} step={step}");
    for id in 0..RUNS {
        let key = RunId::new(u64::from(id));
        let expected = live.iter().find(|entry| entry.run == key).copied();
        assert_eq!(
            wheel.get_kind(key),
            expected.map(|entry| entry.kind),
            "seed={seed} step={step} run={id}"
        );
        assert_eq!(
            wheel.get_entry(key),
            expected,
            "seed={seed} step={step} run={id}"
        );
    }
}
