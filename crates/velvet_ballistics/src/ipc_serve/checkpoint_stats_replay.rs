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
    // This replay also runs standalone in check-checkpoint-stats.sh.
    for (stage, actual, counters) in [
        ("emitted", lines, emitted),
        ("pending", stats.take_lines(), pending),
    ] {
        let wanted = expected(counters);
        if actual != wanted {
            return Err(
                format!("{stage} seed={seed} path={path}: {actual:?} != {wanted:?}").into(),
            );
        }
    }
    if !stats.take_lines().is_empty() {
        return Err(format!("duplicate drain seed={seed} path={path}").into());
    }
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
        if seed > 2 || !(1..=3).contains(&path.len()) {
            return Err(format!("invalid prefix seed={seed} path={path}").into());
        }
        if !seen.insert((seed, path)) {
            return Err(format!("duplicate prefix seed={seed} path={path}").into());
        }
        let values = fields
            .map(str::parse::<u8>)
            .collect::<Result<Vec<_>, _>>()?;
        let (pending, emitted) = values.split_at_checked(6).ok_or("missing counters")?;
        let pending: [u8; 6] = pending.try_into()?;
        let emitted: [u8; 6] = emitted.try_into()?;
        replay(seed, path, pending.map(expand), emitted.map(expand))?;
    }
    // Three starting states, five operations, all paths of length 1, 2 and 3.
    if seen.len() != 465 {
        return Err(format!("expected 465 checkpoint prefixes, got {}", seen.len()).into());
    }
    Ok(())
}
