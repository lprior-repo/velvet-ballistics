//! Replay every edge in TLC discovery order. No scheduler state is seeded from
//! a trace: the initial state uses Default, and all successors use real calls.
#![forbid(unsafe_code)]
use std::collections::HashMap;
use std::io::{self, BufRead};

#[path = "../../crates/vb_runtime/src/shard/checkpoint_due.rs"]
mod checkpoint_due;
mod shard {
    pub(crate) use crate::checkpoint_due;
}
mod progress {
    include!("../../crates/vb_runtime/src/runtime/checkpoint_worker/progress.rs");
    impl Progress {
        pub(super) fn positions(self) -> [u64; 3] {
            [self.attempted, self.saved, self.too_large]
        }
    }
}

#[derive(Clone, Copy)]
struct Run {
    progress: progress::Progress,
    live: u64,
    target: u64,
    cursor: u64,
    pause: u64,
}

impl Run {
    fn key(self) -> String {
        let [attempted, saved, large] = self.progress.positions();
        let ready = if self.progress.ready(self.live, 256) {
            "TRUE"
        } else {
            "FALSE"
        };
        format!(
            "{}|{attempted}|{saved}|{large}|{}|{}|{}|{ready}",
            self.live, self.target, self.cursor, self.pause
        )
    }

    fn step(&mut self, action: &str, live: u64) {
        use shard::checkpoint_due::{due, end};
        if action == "Grow" {
            assert!(live > self.live);
            self.live = live;
            return;
        }
        if self.target == 0 {
            assert!(self.progress.ready(self.live, 256));
            self.progress.started(self.live);
            if action == "FenceFailure" {
                return;
            }
            assert_eq!(action, "Read");
            self.target = self.live;
        }
        if action == "Read" {
            let limit = end(self.cursor, self.target);
            assert!((1..=256).contains(&(limit - self.cursor)));
            for rows in self.cursor + 1..=limit {
                let paused = matches!(rows, 257 | 511 | 512 | 514 | 769);
                if due(rows, self.progress.interval_base(), 256, paused) {
                    self.pause = rows;
                }
            }
            self.cursor = limit;
            return;
        }
        if action != "Failure" {
            assert_eq!(self.cursor, self.target);
            assert_eq!(self.pause == 0, action == "Discard");
        }
        match action {
            "Store" => self.progress.published(self.pause),
            "Oversize" => self.progress.oversized(self.target),
            "Discard" | "Failure" => (),
            _ => panic!("unexpected action {action}"),
        }
        (self.target, self.cursor, self.pause) = (0, 0, 0);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let first = Run {
        progress: progress::Progress::default(),
        live: 255,
        target: 0,
        cursor: 0,
        pause: 0,
    };
    let mut states = HashMap::from([(first.key(), first)]);
    let mut edges = std::collections::HashSet::new();
    for line in io::stdin().lock().lines() {
        let line = line?;
        let fields: Vec<_> = line.split('|').collect();
        assert_eq!(fields.len(), 17);
        let mut run = states[&fields[1..9].join("|")];
        run.step(fields[0], fields[9].parse()?);
        let key = run.key();
        assert_eq!(key, fields[9..].join("|"), "{line}");
        states.insert(key, run);
        edges.insert(line);
    }
    assert_eq!((states.len(), edges.len()), (374, 1262));
    println!(
        "CheckpointWorker: {} Rust states, {} distinct transitions matched",
        states.len(),
        edges.len()
    );
    Ok(())
}
