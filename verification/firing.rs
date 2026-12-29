//! rustc --edition 2024 --test verification/firing.rs for retained regressions.
//! Without --test, read decimal current/retired/captured triples from stdin.
#![forbid(unsafe_code)]

#[path = "../crates/vb_runtime/src/shard/timer_authority.rs"]
mod timer_authority;

fn replay([current, retired, captured]: [u64; 3]) {
    // Compute in mathematical range, narrowing only the final answers.
    let live = u128::from(current);
    let floor = u128::from(retired);
    let offset = u128::from(captured);
    let successor = if live < floor { floor + 1 } else { live + 1 };
    let expected = (
        u64::try_from(successor).ok(),
        live.abs_diff(offset) == 0,
        u64::try_from(live + offset + 1).ok(),
    );
    let actual = (
        timer_authority::next_generation(current, retired),
        timer_authority::matches_generation(current, captured),
        timer_authority::journal_generation(current, captured),
    );
    assert_eq!(
        actual, expected,
        "current={current} retired={retired} captured={captured}"
    );
}

#[cfg(not(test))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut count = 0;
    for line in std::io::stdin().lines() {
        let line = line?;
        let mut fields = line.split_ascii_whitespace();
        let mut row = [0; 3];
        for value in &mut row {
            *value = fields.next().ok_or("missing field")?.parse()?;
        }
        if fields.next().is_some() {
            return Err("extra field".into());
        }
        replay(row);
        count += 1;
    }
    if count == 0 {
        return Err("no rows".into());
    }
    println!("replayed {count} firing triples");
    Ok(())
}

#[test]
fn independent_generation_limits() {
    // Retired exhaustion cannot suppress the journal. Conversely, overflow
    // of either journal addition need not exhaust the generation counter.
    replay([0, u64::MAX, 0]);
    replay([0, 0, u64::MAX]);
    replay([1 << 63, 0, 1 << 63]);
    // A matching capture can still yield the last representable journal ID.
    replay([u64::MAX / 2, 0, u64::MAX / 2]);
}
