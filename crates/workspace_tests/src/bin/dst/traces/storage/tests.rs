use super::super::{Writer, encode, minimize, parse, replay as dispatch};
use super::*;
use Op::*;

#[test]
fn mixed_group_survives_lost_report_and_retry() {
    let mut ops = vec![Submit, Ack, Drop, Restart, Submit, Ack, Ack, Restart];
    for (steps, durable, acknowledged, pending) in [
        (8, 4, 4, 0),
        (6, 3, 3, 1),
        (5, 3, 1, 3),
        (4, 3, 1, 0),
        (3, 3, 1, 1),
        (2, 1, 1, 3),
        (1, 0, 0, 4),
    ] {
        ops.truncate(steps);
        assert_eq!(
            dispatch(&ops, Writer::Storage),
            Ok(Outcome {
                failure: None,
                steps,
                durable,
                acknowledged,
                pending
            }),
            "steps={steps} {ops:?}"
        );
    }
    assert_eq!(
        minimize(STORAGE_EXAMPLE, Writer::Storage, 128),
        Err(Error::NoFailure)
    );
}

#[test]
fn storage_trace_rejects_simulated_faults_and_wrong_backend() {
    let encoded = encode(STORAGE_EXAMPLE, Writer::Storage);
    let decode = |writer| {
        encoded
            .as_deref()
            .map_err(|&error| error)
            .and_then(|text| parse(text, writer))
    };
    assert_eq!(decode(Writer::Storage), Ok(STORAGE_EXAMPLE.to_vec()));
    assert_eq!(decode(Writer::Correct), Err(Error::Header));
    assert_eq!(
        parse(&format!("{HEADER}\nsync_fail\n"), Writer::Storage),
        Err(Error::Operation)
    );
    assert_eq!(
        dispatch(&[Submit, SyncFail], Writer::Storage),
        Err(Error::Operation)
    );
    assert_eq!(
        dispatch(&[Submit, Ack, Drop, Ack], Writer::Storage),
        Err(Error::Prerequisite)
    );
}

#[test]
fn every_group_boundary_reopens_with_or_without_a_lost_reply() {
    // Vary restart after submission, after the first and second confirmed
    // reports, and loss of the mixed group's report. Always reopen at end.
    for mask in 0u8..16 {
        let mut ops = vec![Submit];
        for (cut, group) in [(1, 0), (2, 1), (4, 2)] {
            if mask & cut != 0 {
                ops.extend([Restart, Inspect, Submit]);
            }
            if group == 1 && mask & 8 != 0 {
                ops.extend([Drop, Restart, Inspect, Submit]);
            }
            ops.push(Ack);
        }
        ops.extend([Restart, Inspect]);
        assert_eq!(
            dispatch(&ops, Writer::Storage),
            Ok(Outcome {
                failure: None,
                steps: ops.len(),
                durable: 4,
                acknowledged: 4,
                pending: 0
            }),
            "mask={mask} {ops:?}"
        );
    }
}
