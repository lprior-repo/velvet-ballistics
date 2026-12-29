#![forbid(unsafe_code)]
//! Replay both terminal Collect cuts against actual persisted authority and owned state.
#[path = "vb_f1_owned_continuation_common/arenas.rs"]
mod arenas;
#[path = "vb_f1_owned_continuation_common/evidence.rs"]
mod evidence;
#[path = "vb_f1_owned_continuation_common/receipt.rs"]
mod receipt;
#[path = "vb_f1_owned_continuation_common/support.rs"]
mod support;

use support::{EXIT, FINISH, Fixture, ROOT, TestResult, at_cut, drive};
use vb_core::value_store::transport::CheckpointTransportError as Bounds;
use vb_core::{ListId, SlotValue};
use vb_runtime::engine::{EvidenceEvent, RuntimeSignal};
use vb_runtime::run_continuation::{
    ContinuationCut, ContinuationTransportLimits as Limits, RunContinuationError as Error,
    RunContinuationV1 as Image, TransportFailure as Failure,
};
use vb_runtime::shard::types::RegisteredExecutionMode;
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

const ROWS: &str = include_str!("fixtures/owned_continuation.txt");
const FAULTS: [&str; 10] = [
    "Attempt",
    "Boundary",
    "Clean",
    "Digest",
    "Limit",
    "Root",
    "Sequence",
    "Trailing",
    "Truncated",
    "Version",
];

fn limits(component: usize) -> TestResult<Limits> {
    Ok(Limits::new(component, 67_108_864, 16_777_216)?)
}

// An internally consistent but semantically false cut must reach strong validation.
fn rewrite_image(bytes: &mut [u8], f: &Fixture, fault: &str) -> TestResult {
    let offset = postcard::to_allocvec(&f.expected)?
        .len()
        .checked_add(1 + 64)
        .ok_or("cut offset overflow")?;
    if fault == "Boundary" {
        *bytes.get_mut(offset).ok_or("cut")? ^= 1;
    } else {
        let mut frame = f.state.frame.checkpoint_v1();
        let original = postcard::to_allocvec(&frame)?;
        let start = bytes
            .windows(original.len())
            .position(|w| w == original)
            .ok_or("frame")?;
        let root = frame
            .slots
            .get_mut(usize::from(f.input.get()))
            .ok_or("root")?;
        try_assert_eq!(*root, Some(SlotValue::List(ROOT)))?;
        *root = Some(SlotValue::List(ListId::new(0)));
        let replacement = postcard::to_allocvec(&frame)?;
        try_assert_eq!(replacement.len(), original.len())?;
        let end = start
            .checked_add(original.len())
            .ok_or("frame end overflow")?;
        bytes
            .get_mut(start..end)
            .ok_or("frame bytes")?
            .copy_from_slice(&replacement);
    }
    let end = bytes.len().checked_sub(32).ok_or("digest")?;
    let (body, digest) = bytes.split_at_mut(end);
    digest.copy_from_slice(&blake3::derive_key(
        "velvet-ballistics/run-continuation/v1",
        body,
    ));
    Ok(())
}

fn inject(bytes: &mut Vec<u8>, f: &mut Fixture, fault: &str) -> TestResult<Limits> {
    match fault {
        "Clean" => (),
        "Limit" => return limits(bytes.len().checked_sub(1).ok_or("empty")?),
        "Version" => *bytes.first_mut().ok_or("version")? = 2,
        "Truncated" => {
            bytes.pop().ok_or("empty")?;
        }
        "Trailing" => bytes.push(0),
        "Digest" => *bytes.last_mut().ok_or("digest")? ^= 1,
        "Sequence" => f.expected.prior_seq = vb_storage::EventSeq::new(2),
        "Attempt" => f.expected.run_attempt = core::num::NonZeroU16::new(2).ok_or("attempt")?,
        "Root" | "Boundary" => rewrite_image(bytes, f, fault)?,
        _ => return Err("unknown injection".into()),
    }
    limits(bytes.len())
}

fn refusal(error: Failure, ordinary: Error) -> TestResult<&'static str> {
    match (error, ordinary) {
        (Failure::UnsupportedVersion(2), Error::UnsupportedVersion { version: 2 }) => Ok("Version"),
        (Failure::Integrity, Error::Digest) => Ok("Digest"),
        (Failure::Bounds(Bounds::Malformed("truncated")), Error::Codec(_)) => Ok("Truncated"),
        (Failure::Bounds(Bounds::Malformed("trailing_bytes")), Error::TrailingBytes) => {
            Ok("Trailing")
        }
        (Failure::Bounds(Bounds::Malformed("authority_bytes")), Error::SequenceIdentity) => {
            Ok("Sequence")
        }
        (Failure::Bounds(Bounds::Malformed("authority_bytes")), Error::AttemptIdentity) => {
            Ok("Attempt")
        }
        (Failure::Strong(e), Error::OwnedRoot) if matches!(*e, Error::OwnedRoot) => Ok("Root"),
        (Failure::Strong(e), Error::BoundaryState) if matches!(*e, Error::BoundaryState) => {
            Ok("Boundary")
        }
        other => Err(format!("unexpected refusal pair: {other:?}").into()),
    }
}

fn suffix(f: &Fixture, image: Image) -> TestResult<String> {
    let mut state = image.restore(f.authority()?)?;
    let mut expected = f.state.clone();
    expected.registered_execution = RegisteredExecutionMode::ReconcileOnly;
    try_assert_eq!(state, expected)?;
    let mut starts = Vec::new();
    let mut finished = false;
    for _ in 0..2 {
        let (signal, events) = drive(&mut state, 1)?;
        starts.extend(events.iter().filter_map(|event| match event {
            EvidenceEvent::StepStarted { step } => Some(*step),
            _ => None,
        }));
        if signal == RuntimeSignal::Finished(SlotValue::List(ROOT)) {
            finished = true;
            break;
        }
        try_assert_eq!(signal, RuntimeSignal::StepBudgetExhausted)?;
    }
    ensure!(finished)?;
    try_assert_eq!(state.frame.executed(), 12)?;
    try_assert_eq!(starts.last(), Some(&EXIT))?;
    let count = |step| starts.iter().filter(|s| **s == step).count();
    Ok(format!("TRUE|Restored|{}|{}", count(FINISH), count(EXIT)))
}

fn observe(f: &mut Fixture, after: bool, fault: &str) -> TestResult<String> {
    try_assert_eq!(f.source.source, support::SOURCE.as_bytes())?;
    let authority = f.authority()?;
    let plain = Image::capture(&f.state, &authority)?;
    let cut = if after {
        ContinuationCut::AfterCollectFinish
    } else {
        ContinuationCut::BeforeCollectFinish
    };
    try_assert_eq!(plain.cut(), cut)?;
    let mut bytes = plain.to_bytes()?;
    let bounded = Image::capture_transport(&f.state, &authority, limits(bytes.len())?)?;
    try_assert_eq!(bounded.as_bytes(), bytes.as_slice())?;
    let original = f.expected;
    let limit = inject(&mut bytes, f, fault)?;
    let authority = f.authority()?;
    f.expected = original;
    let err = match Image::from_transport_bytes(&bytes, &authority, limit) {
        Ok((image, _)) => return suffix(f, image),
        Err(err) => err,
    };
    let decoded = if err.strong_decode_started {
        "TRUE"
    } else {
        "FALSE"
    };
    let plain = Image::from_bytes(&bytes, &authority);
    let verdict = match (err.failure, plain) {
        (Failure::Bounds(Bounds::Bound("component_bytes")), Ok(image)) if image.cut() == cut => {
            "Limit"
        }
        (failure, Err(reason)) => refusal(failure, reason)?,
        other => return Err(format!("unexpected decode: {other:?}").into()),
    };
    Ok(format!("{decoded}|{verdict}|0|0"))
}

fn compare(actual: &str, rows: &str) -> TestResult {
    try_assert_eq!(actual, rows)?;
    Ok(())
}

#[test]
fn owned_continuation_replay() -> TestResult {
    let mut actual = String::new();
    for (cut, after) in [("After", true), ("Before", false)] {
        let mut fixture = at_cut(after)?;
        let original = fixture.state.clone();
        for fault in FAULTS {
            let observation =
                observe(&mut fixture, after, fault).map_err(|e| format!("{cut}/{fault}: {e}"))?;
            try_assert_eq!(fixture.state, original)?;
            actual.push_str(&format!("{cut}|{fault}|{observation}\n"));
        }
    }
    compare(&actual, ROWS)?;
    // Mutate the observed projection, not the TLC oracle. Each must break conformance.
    for (from, to) in [
        ("Digest|FALSE", "Digest|TRUE"),
        ("TRUE|Root|0|0", "TRUE|Restored|0|1"),
        ("Restored|0|1", "Restored|1|1"),
    ] {
        let mutant = actual.replacen(from, to, 1);
        ensure!(compare(&mutant, ROWS).is_err(), "survived: {from} -> {to}")?;
    }
    Ok(())
}
