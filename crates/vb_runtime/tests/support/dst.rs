//! Bounded, reproducible schedule generation for runtime integration tests.
//! Choices depend only on the seed and call order. Never use this RNG for secrets.

use std::env;

pub(super) struct Simulation {
    seed: u64,
    state: u64,
    draws: u64,
}

impl Simulation {
    pub(super) fn seed(&self) -> u64 {
        self.seed
    }

    // SplitMix64 with explicit modular arithmetic. Freeze constants and range
    // mapping so a dependency or compiler upgrade cannot change a trace.
    fn next(&mut self) -> u64 {
        self.draws = self.draws.saturating_add(1);
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub(super) fn choose(&mut self, limit: u32) -> u32 {
        assert_ne!(limit, 0, "empty choice set");
        let product = u128::from(self.next()).wrapping_mul(u128::from(limit));
        // The high word is strictly smaller than the u32 limit.
        u32::try_from(product >> 64).unwrap_or_else(|_| unreachable!())
    }
}

impl Drop for Simulation {
    fn drop(&mut self) {
        if std::thread::panicking() {
            // A broken stderr during unwinding must not trigger a second panic.
            use std::io::Write;
            let _diagnostic = writeln!(
                std::io::stderr().lock(),
                "Replay with VB_DST_SEED={} VB_DST_CASES=1 ({} draws)",
                self.seed(),
                self.draws
            );
        }
    }
}

fn parameter(key: &str, default: u64) -> u64 {
    if env::var_os(key).is_none() {
        return default;
    }
    let value = env::var(key).ok().and_then(|s| s.parse().ok());
    assert!(value.is_some(), "{key} must be a decimal u64");
    value.unwrap_or_default()
}

pub(super) fn campaign(mut run: impl FnMut(&mut Simulation)) {
    let first = parameter("VB_DST_SEED", 0);
    let count = parameter("VB_DST_CASES", 128);
    assert!(
        (1..=1_000_000).contains(&count),
        "VB_DST_CASES must be in 1..=1000000"
    );
    for offset in 0..count {
        let seed = first.wrapping_add(offset);
        run(&mut Simulation {
            seed,
            state: seed,
            draws: 0,
        });
    }
}

#[test]
fn schedule_is_stable() {
    let mut sim = Simulation {
        seed: 0,
        state: 0,
        draws: 0,
    };
    assert_eq!(sim.next(), 0xe220_a839_7b1d_cdaf);
    assert_eq!(sim.choose(10), 4);
    assert_eq!(sim.choose(1), 0);
}
