#![forbid(unsafe_code)]
//! Check two successive scheduling decisions and how a prefix becomes installable.
//! The journal and the image decoder are exercised separately by the TLC replays.

#[path = "../../crates/vb_runtime/src/runtime/checkpoint_startup/choice.rs"]
mod choice;
#[path = "../../crates/vb_runtime/src/shard/checkpoint_due.rs"]
mod clock;
#[path = "../../crates/vb_runtime/src/runtime/checkpoint_startup/fit.rs"]
mod fit;

#[kani::proof]
fn checkpoint_turns_respect_sync() {
    let (cursor, synced): (u64, u64) = kani::any();
    let first = clock::end(cursor, synced);
    let second = clock::end(first, synced);
    let start = u128::from(cursor);
    let stop = u128::from(synced);
    assert_eq!(
        u128::from(first),
        stop.min(start + 256),
        "first durable slice"
    );
    assert_eq!(
        u128::from(second),
        stop.min(start + 512),
        "second durable slice"
    );
    kani::cover!(first < second && second == u64::MAX, "end of sequence");
    kani::cover!(first == synced && synced < cursor, "rolled back");
    kani::cover!(first < second && second < synced, "still behind");
}

#[kani::proof]
fn checkpoint_restarts_interval_only_after_save() {
    let (saved, first, next, every): (u64, u64, u64, u64) = kani::any();
    let (paused, again): (bool, bool) = kani::any();
    let wrote = clock::due(first, saved, every, paused);
    let repeat = clock::due(next, if wrote { first } else { saved }, every, again);
    let gap = u128::from(every);
    let expected = paused && gap > 0 && u128::from(first) >= u128::from(saved) + gap;
    assert_eq!(wrote, expected, "first pause interval");
    let base = if expected { first } else { saved };
    assert_eq!(
        repeat,
        again && gap > 0 && u128::from(next) >= u128::from(base) + gap,
        "second pause interval"
    );
    kani::cover!(wrote && !repeat && next == first && again, "no duplicate");
    kani::cover!(!wrote && repeat && !paused, "deferred save");
    kani::cover!(wrote && repeat && next == u64::MAX, "last save");
}

#[kani::proof]
fn checkpoint_selection_requires_matching_cut() {
    let (key, covered, last): (u64, u64, u64) = kani::any();
    let (index, len): (usize, usize) = kani::any();
    let (same, digest, enabled, shadow): (bool, bool, bool, bool) = kani::any();
    let cut = fit::boundary(index, len);
    let selected = cut.is_some() && fit::fits(same, key, covered, last, digest);
    let image = choice::use_image(enabled, shadow, selected);
    let refused = !same || !digest || last != covered || covered != key || index >= len;
    assert_eq!(image, enabled && !shadow && !refused, "prefix identity");
    if let Some(cut) = cut {
        assert!(cut <= len && cut.checked_sub(1) == Some(index));
    }
    kani::cover!(image && cut == Some(len), "exact tail");
    kani::cover!(enabled && shadow && selected && !image, "shadow comparison");
    kani::cover!(enabled && !shadow && same && !digest && !image, "fork");
}

#[kani::proof]
fn checkpoint_retry_requires_clean_install_refusal() {
    let (on, selected, refused, clean): (bool, bool, bool, bool) = kani::any();
    let replay = choice::retry_full(on, selected, refused, clean);
    assert_eq!(
        !replay,
        !on || !selected || !refused || !clean,
        "cleanup authority"
    );
    kani::cover!(replay, "fallback");
    kani::cover!(
        on && selected && refused && !clean && !replay,
        "cleanup failed"
    );
    kani::cover!(on && selected && !refused && clean && !replay, "accepted");
}
