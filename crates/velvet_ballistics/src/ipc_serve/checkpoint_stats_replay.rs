//! All prefixes printed by CheckpointStats.tla. Codes 9 and 10 denote MAX-1
//! and MAX. Unseeded counters cannot exceed 6 in three steps.
use super::CheckpointStats;
use std::collections::BTreeSet;

type Check = Result<(), Box<dyn std::error::Error>>;
const SEQ: u64 = 87_654_321;
const BODY: &str = "Image.Body";
const RUN: &str = "Image.Run";

fn initial(seed: u8) -> CheckpointStats {
    let near = u64::MAX.saturating_sub(1);
    if seed == 0 {
        return CheckpointStats::default();
    }
    CheckpointStats {
        attempts: near,
        selected: near,
        matches: if seed == 1 { near } else { 0 },
        mismatches: if seed == 2 { near } else { 0 },
        rejected: [(BODY.into(), near), (RUN.into(), near)].into(),
    }
}

fn expand(value: u8) -> u64 {
    match value {
        9 => u64::MAX.saturating_sub(1),
        10 => u64::MAX,
        _ => u64::from(value),
    }
}

fn expected([attempts, selected, yes, no, body, run]: [u64; 6]) -> Vec<String> {
    if attempts == 0 {
        return Vec::new();
    }
    let mut lines = vec![format!(
        "checkpoint startup: attempts={attempts} selected={selected} shadow_matches={yes} shadow_mismatches={no}"
    )];
    for (label, count) in [(BODY, body), (RUN, run)] {
        if count != 0 {
            lines.push(format!("checkpoint rejected: reason={label} count={count}"));
        }
    }
    lines
}

fn replay(seed: u8, path: &str, pending: [u64; 6], emitted: [u64; 6]) -> Check {
    let mut stats = initial(seed);
    let mut lines = Vec::new();
    for action in path.bytes() {
        lines.clear();
        match action {
            b'1' => stats.record(None, None, [RUN, BODY]),
            b'2' => stats.record(Some(SEQ), Some(true), [RUN]),
            b'3' => stats.record(Some(SEQ), Some(false), [BODY, BODY]),
            b'4' => stats.record(Some(SEQ), None, std::iter::empty::<&str>()),
            b'5' => lines = stats.take_lines(),
            _ => return Err("unknown stats action".into()),
        }
    }
    assert_eq!(lines, expected(emitted), "emitted seed={seed} path={path}");
    assert_eq!(
        stats.take_lines(),
        expected(pending),
        "pending seed={seed} path={path}"
    );
    assert!(stats.take_lines().is_empty(), "duplicate drain");
    Ok(())
}

#[test]
fn all_checkpoint_stats_prefixes() -> Check {
    let fixture = include_str!("../../tests/fixtures/checkpoint/stats.tsv");
    let mut seen = BTreeSet::new();
    for row in fixture.lines() {
        let mut fields = row.split('\t');
        let seed = fields.next().ok_or("missing seed")?.parse::<u8>()?;
        let path = fields.next().ok_or("missing path")?;
        assert!(seed <= 2 && (1..=3).contains(&path.len()));
        assert!(seen.insert((seed, path)));
        let values = fields
            .map(str::parse::<u8>)
            .collect::<Result<Vec<_>, _>>()?;
        let (pending, emitted) = values.split_at_checked(6).ok_or("missing counters")?;
        let pending: [u8; 6] = pending.try_into()?;
        let emitted: [u8; 6] = emitted.try_into()?;
        replay(seed, path, pending.map(expand), emitted.map(expand))?;
    }
    // Three starting states, five operations, all paths of length 1, 2 and 3.
    assert_eq!(seen.len(), 465);
    Ok(())
}
