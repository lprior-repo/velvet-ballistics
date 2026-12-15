//! Golden outputs captured with Chrono 0.4.44 and the pre-migration vb_core.
//! Each TSV starts with the original input, including noncanonical spellings.
#![forbid(unsafe_code)]

use vb_core::{RunId, UtcTimestamp, diagnostic::DiagnosticCode, errors::CoreError};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const TIMESTAMPS: &str = include_str!("fixtures/timestamps.tsv");
const PARSE: &str = include_str!("fixtures/parse.tsv");
const ERRORS: &str = include_str!("fixtures/errors.tsv");

fn fields<const N: usize>(row: &str) -> TestResult<[&str; N]> {
    row.split('\t')
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| format!("expected {N} columns in {row:?}").into())
}

fn decode_hex(hex: &str) -> TestResult<Vec<u8>> {
    let pairs = hex.as_bytes().chunks_exact(2);
    if !pairs.remainder().is_empty() {
        return Err("truncated postcard fixture".into());
    }
    pairs
        .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
        .collect()
}

fn assert_wire(timestamp: UtcTimestamp, raw: &str, json: &str, bytes: &[u8]) {
    assert_eq!(
        serde_json::to_string(&timestamp).as_deref().ok(),
        Some(json),
        "{raw}"
    );
    assert_eq!(
        postcard::to_allocvec(&timestamp).as_deref().ok(),
        Some(bytes),
        "{raw}"
    );
    assert_eq!(
        serde_json::from_str::<UtcTimestamp>(json).ok(),
        Some(timestamp),
        "{raw}"
    );
    assert_eq!(
        postcard::from_bytes::<UtcTimestamp>(bytes).ok(),
        Some(timestamp),
        "{raw}"
    );
}

fn assert_time(timestamp: UtcTimestamp, seconds: i64, nanos: u32, display: &str, rfc3339: &str) {
    assert_eq!(timestamp.timestamp(), seconds, "{rfc3339}");
    assert_eq!(timestamp.timestamp_subsec_nanos(), nanos, "{rfc3339}");
    assert_eq!(timestamp.to_string(), display);
    assert_eq!(timestamp.to_rfc3339(), rfc3339);
}

#[test]
fn chrono_json_and_postcard_match_byte_for_byte() -> TestResult {
    for row in TIMESTAMPS.lines() {
        let [raw, secs, nanos, json, hex, display, rfc3339] = fields(row)?;
        let seconds = secs.parse()?;
        let nanos = nanos.parse()?;
        let stamp = UtcTimestamp::from_timestamp(seconds, nanos)
            .ok_or_else(|| format!("could not reconstruct {raw}"))?;
        assert_time(stamp, seconds, nanos, display, rfc3339);
        assert_wire(stamp, raw, json, &decode_hex(hex)?);
    }
    Ok(())
}

fn assert_parse(raw: &str, expected: &str, json: &str, bytes: &[u8]) {
    let canonical = |stamp: UtcTimestamp| format!("{stamp:?}");
    let want = (expected != "reject").then_some(expected);
    assert_eq!(
        raw.parse::<UtcTimestamp>().ok().map(canonical).as_deref(),
        want,
        "{raw}"
    );
    assert_eq!(
        serde_json::from_str::<UtcTimestamp>(json)
            .ok()
            .map(canonical)
            .as_deref(),
        want,
        "{raw}"
    );
    assert_eq!(
        postcard::from_bytes::<UtcTimestamp>(bytes)
            .ok()
            .map(canonical)
            .as_deref(),
        want,
        "{raw}"
    );
}

#[test]
fn chrono_relaxed_input_acceptance_and_normalization() -> TestResult {
    for row in PARSE.lines() {
        let [raw, expected] = fields(row)?;
        assert_parse(
            raw,
            expected,
            &serde_json::to_string(raw)?,
            &postcard::to_allocvec(raw)?,
        );
    }
    Ok(())
}

fn assert_strict_rejection(raw: &str) {
    assert_eq!(
        UtcTimestamp::parse_from_rfc3339(raw),
        Err(vb_core::ParseTimestampError),
        "{raw:?}"
    );
}

#[test]
fn offset_minutes_stop_at_59_for_both_signs() -> TestResult {
    for (raw, expected) in [
        ("1970-01-01T00:00:00+00:59", "1969-12-31T23:01:00Z"),
        ("1970-01-01T00:00:00-00:59", "1970-01-01T00:59:00Z"),
        ("1970-01-01T00:00:00+00:60", "reject"),
        ("1970-01-01T00:00:00-00:60", "reject"),
    ] {
        assert_parse(
            raw,
            expected,
            &serde_json::to_string(raw)?,
            &postcard::to_allocvec(raw)?,
        );
        if expected == "reject" {
            assert_strict_rejection(raw);
        } else {
            let parsed = UtcTimestamp::parse_from_rfc3339(raw)?;
            if format!("{parsed:?}") != expected {
                return Err(format!("{raw} parsed as {parsed:?}, expected {expected}").into());
            }
        }
    }
    Ok(())
}

#[test]
fn trailing_whitespace_is_accepted_only_by_relaxed_readers() -> TestResult {
    for raw in [
        "1970-01-01T00:00:00Z  ",
        "1970-01-01T00:00:00z\n",
        "1969-12-31T19:00:00-05:00\r\n",
        "1970-01-01T00:00:00+00:00\u{2002}",
    ] {
        assert_parse(
            raw,
            "1970-01-01T00:00:00Z",
            &serde_json::to_string(raw)?,
            &postcard::to_allocvec(raw)?,
        );
        assert_strict_rejection(raw);
    }
    Ok(())
}

#[test]
fn chrono_fixture_sizes() {
    assert_eq!(TIMESTAMPS.lines().count(), 25);
    assert_eq!(PARSE.lines().count(), 32);
    assert_eq!(ERRORS.lines().count(), 6);
}

#[test]
fn chrono_timestamp_boundaries_and_offsets() {
    assert_eq!(
        UtcTimestamp::parse_from_rfc3339("1969-12-31T19:00:00-05:00").ok(),
        Some(UtcTimestamp::UNIX_EPOCH)
    );
    assert_eq!(
        UtcTimestamp::from_timestamp_millis(-1)
            .map(|t| (t.timestamp(), t.timestamp_subsec_nanos())),
        Some((-1, 999_000_000))
    );
    assert_eq!(
        UtcTimestamp::from_timestamp(-1, 999_999_999).map(|t| t.timestamp_millis()),
        Some(-1)
    );
    assert_eq!(
        UtcTimestamp::from_timestamp(59, 1_500_000_000).map(|t| t.timestamp_millis()),
        Some(60_500)
    );
    assert_eq!(UtcTimestamp::from_timestamp(58, 1_000_000_000), None);
    assert_eq!(UtcTimestamp::from_timestamp(59, 2_000_000_000), None);
    assert_eq!(UtcTimestamp::from_timestamp(-8_334_601_228_801, 0), None);
    assert_eq!(UtcTimestamp::from_timestamp(8_210_266_876_800, 0), None);
}

// CoreError has no serde representation. Its Debug output includes the UTC
// timestamp while Display exposes the diagnostic text without that field.
fn assert_diagnostic(error: &CoreError, display: &str, debug: &str) {
    assert_eq!(error.to_string(), display);
    assert_eq!(format!("{error:?}"), debug);
}

#[test]
fn chrono_core_error_diagnostics() -> TestResult {
    let bead_id = Some(RunId::new(7));
    for (i, line) in ERRORS.lines().enumerate() {
        let [raw, display, debug] = fields(line)?;
        let timestamp = raw
            .parse::<UtcTimestamp>()
            .map_err(|_| format!("invalid error time {raw}"))?;
        let error = match i {
            0 => CoreError::LifecycleStorageUnavailable {
                code: DiagnosticCode::new(0x1501),
                context: "disk full".into(),
                timestamp,
                bead_id,
            },
            1 => CoreError::LifecycleDuplicateRequest {
                code: DiagnosticCode::new(0x1502),
                context: "dup request".into(),
                timestamp,
                bead_id,
                command: Some("run"),
            },
            2 => CoreError::LifecycleStaleRequest {
                code: DiagnosticCode::new(0x1503),
                context: "stale".into(),
                timestamp,
                bead_id,
                command: None,
            },
            3 => CoreError::LifecycleInvalidTransition {
                code: DiagnosticCode::new(0x1504),
                context: "bad state".into(),
                timestamp,
                bead_id,
                command: Some("step"),
            },
            4 => CoreError::JournalWriteFailure {
                code: DiagnosticCode::new(0x1505),
                context: "io fail".into(),
                timestamp,
                bead_id,
            },
            5 => CoreError::ReplayCorruption {
                code: DiagnosticCode::new(0x1506),
                context: "checksum fail".into(),
                timestamp,
                bead_id,
            },
            _ => return Err("unexpected diagnostic".into()),
        };
        assert_diagnostic(&error, display, debug);
    }
    Ok(())
}

#[test]
fn zone_adjustment_must_stay_in_the_legacy_utc_range() {
    for (local, expected) in [
        ("-262143-01-01T00:00:00+00:01", None),
        ("+262142-12-31T23:59:59-00:01", None),
        ("-262143-01-01T00:00:00-00:01", Some(-8_334_601_228_740)),
        ("+262142-12-31T23:59:59+00:01", Some(8_210_266_876_739)),
    ] {
        assert_eq!(
            local
                .parse::<UtcTimestamp>()
                .ok()
                .map(UtcTimestamp::timestamp),
            expected,
            "{local}"
        );
    }
}
