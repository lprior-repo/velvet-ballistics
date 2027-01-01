//! Finite mathematical reference checks. Each original ordinal determines
//! both payload and tombstone status. Keeping the exact winning ordinal is
//! therefore stronger than checking just the winning version.
use super::{Check, Proof, progress};
use std::cmp::Reverse;

fn winner(rows: &[(u8, usize)], epoch: u8) -> Option<(u8, usize)> {
    rows.iter()
        .filter(|(v, _)| *v <= epoch)
        .min_by_key(|&&(v, i)| (Reverse(v), i))
        .copied()
}

#[test]
fn snapshot_reference() {
    let pairs = (0..4).flat_map(|a| (0..4).map(move |b| [a, b]));
    for [a, b] in pairs.clone() {
        for [c, d] in pairs.clone() {
            let rows = [(a, 0), (b, 1), (c, 2), (d, 3)];
            check_versions(&rows);
        }
    }
}

fn check_versions(rows: &[(u8, usize)]) {
    for horizon in 0..4 {
        let mut sorted = rows.to_vec();
        sorted.sort_by_key(|&(v, i)| (Reverse(v), i));
        let (recent, old) = sorted.split_at(sorted.partition_point(|&(v, _)| v > horizon));
        let kept: Vec<_> = recent.iter().chain(old.first()).copied().collect();
        for epoch in horizon..4 {
            assert_eq!(winner(rows, epoch), winner(&kept, epoch));
        }
    }
}

#[test]
fn capacity_sweep() -> Check<()> {
    for n in 1_i64..=500 {
        for w in 1..=n {
            let high = super::ceil(n, w)?;
            crate::need(super::mul(w, high)? >= n, "E_TEST")?;
            crate::need(super::mul(w, super::sum(&[high, -1])?)? < n, "E_TEST")?;
        }
    }
    Ok(())
}

#[test]
fn queue_termination_counterexample() -> Check<()> {
    let mut p = Proof::new(1_000_000)?;
    progress::queue(&mut p, 1_000_000)?;
    super::same(p.count(), 8)?;
    // A zero-change step can stutter forever. No proof may authorize that
    // step as strictly decreasing, even if the queue has room.
    let stutter: &[&[i64]] = &[&[0, 1, -1], &[0, -1, 1], &[0, 1, 0], &[1, -1, 0]];
    crate::need(p.goal("stutter", stutter, &[-1, 1, -1]).is_err(), "E_TEST")?;
    Ok(())
}
