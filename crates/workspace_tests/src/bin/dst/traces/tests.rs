use super::reduce::reduce;
use super::*;
use Op::*;
use Writer::*;

fn parse(text: &str) -> Result<Vec<Op>, Error> {
    super::parse(text, Correct)
}
fn encode(ops: &[Op]) -> Result<String, Error> {
    super::encode(ops, Correct)
}

const REDUCED: &[Op] = &[Submit, Ack, Drop, Restart, Submit, SyncFail, Ack];
const WRONG: &[Op] = &[Submit, Ack, Drop, Restart, Submit, Ack];

#[test]
fn correct_replay_and_fault_boundaries() {
    for (steps, durable, acknowledged, pending) in [
        (2, 0, 0, 0),
        (6, 3, 1, 1),
        (7, 3, 1, 0),
        (10, 3, 1, 3),
        (14, 4, 4, 0),
    ] {
        assert_eq!(
            EXAMPLE
                .get(..steps)
                .ok_or(Error::Size)
                .and_then(|ops| replay(ops, Correct)),
            Ok(Outcome {
                failure: None,
                steps,
                durable,
                acknowledged,
                pending
            })
        );
    }
}

#[test]
fn shorter_wrong_failure_is_rejected() {
    let expected = Failure {
        scenario: HEADER,
        operation: Ack,
        invariant: Invariant::DurableRows,
        expected: Class::ExactPrefix,
        actual: Class::Duplicate,
    };
    let different = Failure {
        invariant: Invariant::ClientAck,
        expected: Class::Advanced,
        actual: Class::Stale,
        ..expected
    };
    assert_eq!(
        replay(WRONG, Competing),
        Ok(Outcome {
            failure: Some(different),
            steps: 6,
            durable: 3,
            acknowledged: 1,
            pending: 1
        })
    );
    assert_eq!(
        replay(EXAMPLE, Competing),
        Ok(Outcome {
            failure: Some(expected),
            steps: 12,
            durable: 5,
            acknowledged: 3,
            pending: 1
        })
    );
    let reduced = minimize(EXAMPLE, Competing, 256);
    assert_eq!(
        reduced,
        Ok(Reduction {
            ops: REDUCED.to_vec(),
            attempts: 39,
            failure: expected
        })
    );
    assert_eq!(
        minimize(EXAMPLE, Duplicate, 256).map(|r| r.ops),
        Ok(WRONG.to_vec())
    );
    assert_eq!(
        replay(REDUCED, Competing).map(|r| r.failure),
        Ok(Some(expected))
    );
}

#[test]
fn lost_report_requires_restart() {
    for ops in [
        [Submit, Ack, Drop, Submit, SyncFail, Ack].as_slice(),
        &[Submit, Ack, Drop, Ack],
        &[Submit, SyncFail],
        &[Submit, Ack, Drop, Restart, Ack],
    ] {
        assert_eq!(replay(ops, Competing), Err(Error::Prerequisite));
    }
}

#[test]
fn budgets_count_all_attempts() {
    for budget in 2..=45 {
        let mut actual = 0usize;
        let reduced = reduce(EXAMPLE, budget, |ops| {
            actual = actual.saturating_add(1);
            replay(ops, Competing)
        });
        assert!(actual <= budget);
        assert_eq!(reduced.as_ref().map(|r| r.attempts), Ok(actual));
        assert_eq!(reduced, minimize(EXAMPLE, Competing, budget));
    }
    assert_eq!(
        minimize(EXAMPLE, Competing, 2).map(|r| r.ops),
        Ok(EXAMPLE.iter().copied().take(12).collect())
    );
    for budget in [0, 1, 4097, usize::MAX] {
        assert_eq!(minimize(EXAMPLE, Duplicate, budget), Err(Error::Budget));
    }
    assert_eq!(minimize(EXAMPLE, Correct, 256), Err(Error::NoFailure));
}

#[test]
fn changing_confirmation_rejected() {
    let mut count = 0usize;
    let unstable = reduce(EXAMPLE, 256, |ops| {
        count = count.saturating_add(1);
        replay(ops, if count == 1 { Duplicate } else { Correct })
    });
    assert_eq!(unstable, Err(Error::Unstable));

    // The reference reduction takes 39 calls including initial replay,
    // prerequisite checks, trial evaluations and their confirmations.
    for fail_at in 1..=39 {
        let mut attempts = 0usize;
        let result = reduce(EXAMPLE, 256, |ops| {
            attempts = attempts.saturating_add(1);
            if attempts == fail_at {
                return Err(Error::Storage);
            }
            replay(ops, Competing)
        });
        assert_eq!(result, Err(Error::Storage), "backend call {fail_at}");
        assert_eq!(attempts, fail_at);
    }
}

#[test]
fn reproducible_typed_roundtrip() {
    for ops in [EXAMPLE, REDUCED, WRONG] {
        assert_eq!(encode(ops).and_then(|text| parse(&text)), Ok(ops.to_vec()));
    }
    let encoded = encode(REDUCED);
    assert_eq!(
        encoded,
        Ok(format!(
            "{HEADER}\nsubmit\nack\ndrop\nrestart\nsubmit\nsync_fail\nack\n"
        ))
    );
    assert_eq!(
        encoded
            .and_then(|text| parse(&text))
            .and_then(|ops| replay(&ops, Competing)),
        replay(REDUCED, Competing)
    );
}

#[test]
fn incompatible_and_sensitive_values_never_echoed() {
    let secret = "PRIVATE_SENTINEL";
    for text in [
        format!("{secret}\ninspect"),
        format!("{HEADER}\n{secret}"),
        format!("{HEADER}\nsubmit {secret}"),
        format!("{HEADER}\ninspect\n{HEADER}"),
    ] {
        let result = parse(&text);
        assert!(matches!(result, Err(Error::Header | Error::Operation)));
        assert!(!format!("{result:?}").contains(secret));
    }
    assert_eq!(
        parse("trace-v2 run73-groups121 empty\ninspect"),
        Err(Error::Header)
    );
    assert_eq!(parse(HEADER), Err(Error::Size));
    assert_eq!(parse(&"x".repeat(MAX_BYTES + 1)), Err(Error::Size));
    assert_eq!(
        parse(&format!("{HEADER}\n{}", "ack\n".repeat(MAX_OPS + 1))),
        Err(Error::Size)
    );
    assert_eq!(encode(&[Inspect; MAX_OPS + 1]), Err(Error::Size));
    assert_eq!(replay(&[], Correct), Err(Error::Size));
}
