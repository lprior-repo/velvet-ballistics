use super::{
    Driver, E, EventSeq, RecoveryError, RunId, TestResult, accepted, admission, deterministic_plan,
    driver,
};
use crate::recovery::RecoveryResult;

const RUN: RunId = RunId::new(818);

// Construct the probe from its history, never from the driver's claimed position.
fn row(replay: &Driver<'_>, prefix: &str, code: u8) -> TestResult<E> {
    let n = u64::try_from(prefix.bytes().filter(|b| b"ABOS".contains(b)).count())?;
    let seq = EventSeq::new(match code {
        b'D' => n.checked_sub(1).ok_or("duplicate without predecessor")?,
        b'G' => n.checked_add(1).ok_or("scalar sequence overflow")?,
        b'M' => u64::MAX - 1,
        b'N' => u64::MAX,
        b'Z' => 0,
        _ => n,
    });
    Ok(match code {
        b'A' => accepted(replay.plan, RUN),
        b'B' => admission(replay.plan, RUN)?,
        b'O' | b'M' | b'N' | b'Z' => E::RunBudgetOriginEvent {
            run: RUN,
            seq,
            started_millis: 7,
        },
        b'S' | b'D' | b'X' | b'G' => E::StepStarted {
            run: if code == b'X' { RunId::new(819) } else { RUN },
            seq,
            step: replay.plan.entry(),
            attempt: 1,
        },
        _ => return Err("unknown scalar probe".into()),
    })
}

fn verdict(result: RecoveryResult<()>) -> TestResult<&'static str> {
    match result {
        Ok(()) => Ok("Ok"),
        Err(RecoveryError::ReplayDivergence { detail, .. })
            if detail == "incomplete bound event sequence" =>
        {
            Ok("Sequence")
        }
        Err(RecoveryError::ReplayDivergence { detail, .. })
            if detail.starts_with("unsupported or out-of-order bound event") =>
        {
            Ok("Dispatch")
        }
        Err(error) => Err(error.into()),
    }
}

fn transition(replay: &mut Driver<'_>, path: &str) -> TestResult<String> {
    let (code, prefix) = path.as_bytes().split_last().ok_or("empty scalar probe")?;
    let event = row(replay, std::str::from_utf8(prefix)?, *code)?;
    let status = verdict(if matches!(*code, b'M' | b'N' | b'Z') {
        replay.validate_sequence(&event)
    } else {
        replay.apply_bound_event(&event)
    })?;
    let pos = match replay.previous_seq {
        None => 0,
        Some(u64::MAX) => 10,
        Some(n) if n == u64::MAX - 1 => 9,
        Some(n) if n < 4 => n.checked_add(1).ok_or("scalar sequence overflow")?,
        Some(_) => return Err("unexpected scalar sequence".into()),
    };
    let closed = u8::from(replay.admission_prefix_closed);
    let started = u8::from(replay.started);
    let origin = u8::from(replay.origin_seen);
    Ok(format!("{path}|{pos}|{closed}{started}{origin}|{status}"))
}

#[test]
fn scalar_barriers_replay_every_tlc_transition() -> TestResult {
    let plan = deterministic_plan()?;
    let mut states = std::collections::HashMap::from([("", driver(&plan, RUN)?)]);
    // BTreeMap orders each parent before its children ('|' sorts after letters).
    let mut edges = std::collections::BTreeMap::new();
    for line in include_str!("scalar.rows").lines() {
        let (path, _) = line.split_once('|').ok_or("bad scalar edge")?;
        check_condition!(edges.insert(path, line).is_none(), "duplicate {path}");
    }
    for (path, expected) in edges {
        let (_, prefix) = path.as_bytes().split_last().ok_or("empty path")?;
        let mut replay = states
            .get(std::str::from_utf8(prefix)?)
            .ok_or("missing parent")?
            .clone();
        check_assert_eq!(transition(&mut replay, path)?, expected, "{path}");
        check_condition!(states.insert(path, replay).is_none());
    }
    check_assert_eq!(states.len(), 27);
    Ok(())
}
