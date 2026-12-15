//! Verify timer proof imports and the two production callers. The shard limit,
//! retention of retired generations and dispatch remain outside Verus.
use super::{Check, normalize, wired, writer};
use regex::Regex;
use std::{fs, path::Path};

const ALLOCATION: &str = "
    pub fn next_pending_timer_generation(&self, run: RunId) -> Option<u64> {
        let current = self
            .pending_timer_get(run)
            .map_or(0, |timer| timer.generation);
        crate::shard::timer_authority::next_generation(
            current,
            self.run_aggregate.retired_generation(run),
        )
        .filter(|next| *next <= self.run_aggregate.generation_limit())
    }";
const IDENTITY: &str = "
    pub fn matches_authority(
        self,
        generation: u64,
        deadline: Instant,
        kind: PendingTimerKind,
    ) -> bool {
        crate::shard::timer_authority::matches_generation(self.generation, generation)
            && self.deadline == deadline
            && self.kind == kind
    }";

fn timer_callers(shard: &Path) -> Check {
    for (file, name, expected) in [
        (
            "impl_parts/chunk_001/tick_drive.rs",
            "next_pending_timer_generation",
            ALLOCATION,
        ),
        ("types/pending_timer.rs", "matches_authority", IDENTITY),
    ] {
        let source = normalize(&fs::read_to_string(shard.join(file))?);
        if !wired(&source, name, expected) {
            return Err(format!("ERROR: timer wiring mismatch in {name}").into());
        }
    }
    Ok(())
}

pub(super) fn check(caller: &Path, proof: &str, path: &Regex) -> Check {
    let file = syn::parse_file(&fs::read_to_string(caller)?)?;
    if !writer::external_module(&file, "timer_authority") {
        return Err("ERROR: timer production path mismatch".into());
    }
    let target =
        r#"#[path = "../../crates/vb_runtime/src/shard/timer_authority.rs"] mod authority;"#;
    if !proof.contains(target) || path.find_iter(proof).count() != 1 {
        return Err("ERROR: timer proof path mismatch".into());
    }
    let calls = [
        "let Some(first) = authority::next_generation(current, retired) else",
        "let Some(second) = authority::next_generation(0, first) else",
        "let stale = authority::matches_generation(second, first);",
        "let live = authority::matches_generation(second, second);",
        "authority::next_generation(u64::MAX, other)",
        "authority::next_generation(other, u64::MAX)",
    ];
    if calls.iter().any(|call| proof.matches(*call).count() != 1) {
        return Err("ERROR: timer proof call mismatch".into());
    }
    timer_callers(caller.parent().ok_or("missing shard directory")?)
}
