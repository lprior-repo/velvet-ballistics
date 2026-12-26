use super::*;
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};

fn baseline_ticket() -> ActionTicket {
    ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(0),
        seq: SeqNo::new(0),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 10,
        fencing_token: 0,
    }
}

#[test]
fn clean_taint_produces_valid_digest() -> proptest::test_runner::TestCaseResult {
    let policy = LivePolicy::new();
    let record = policy.evaluate(
        baseline_ticket(),
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Clean,
    )?;
    proptest::prop_assert_eq!(record.taint, Taint::Clean);
    let bytes = record.input_digest.as_bytes();
    let mut all_zero = true;
    for b in bytes.iter() {
        if *b != 0 {
            all_zero = false;
        }
    }
    proptest::prop_assert!(!all_zero, "digest must be nonzero for canonical input");
    Ok(())
}

#[test]
fn derived_from_secret_taint_produces_valid_digest() -> proptest::test_runner::TestCaseResult {
    let policy = LivePolicy::new();
    let record = policy.evaluate(
        baseline_ticket(),
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::DerivedFromSecret,
    )?;
    proptest::prop_assert_eq!(record.taint, Taint::DerivedFromSecret);
    Ok(())
}

#[test]
fn secret_taint_produces_valid_digest() -> proptest::test_runner::TestCaseResult {
    let policy = LivePolicy::new();
    let record = policy.evaluate(
        baseline_ticket(),
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Secret,
    )?;
    proptest::prop_assert_eq!(record.taint, Taint::Secret);
    Ok(())
}

#[test]
fn random_taint_produces_valid_digest() -> proptest::test_runner::TestCaseResult {
    let policy = LivePolicy::new();
    let record = policy.evaluate(
        baseline_ticket(),
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Random,
    )?;
    proptest::prop_assert_eq!(record.taint, Taint::Random);
    Ok(())
}

#[test]
fn time_dependent_taint_produces_valid_digest() -> proptest::test_runner::TestCaseResult {
    let policy = LivePolicy::new();
    let record = policy.evaluate(
        baseline_ticket(),
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::TimeDependent,
    )?;
    proptest::prop_assert_eq!(record.taint, Taint::TimeDependent);
    Ok(())
}

#[test]
fn all_taint_variants_produce_distinct_digests() -> proptest::test_runner::TestCaseResult {
    let policy = LivePolicy::new();
    let mut digests = Vec::new();
    for taint in [
        Taint::Clean,
        Taint::DerivedFromSecret,
        Taint::Secret,
        Taint::Random,
        Taint::TimeDependent,
    ] {
        let record = policy.evaluate(
            baseline_ticket(),
            PinnedAdmissionPolicy::Unverified,
            b"input",
            taint,
        )?;
        digests.push((taint, record.input_digest));
    }

    let mut remaining = digests.as_slice();
    while remaining.len() > 1 {
        if let Some((first_item, rest)) = remaining.split_first() {
            for second_item in rest.iter() {
                proptest::prop_assert_ne!(
                    first_item.1,
                    second_item.1,
                    "taint {:?} and {:?} produced identical digests",
                    first_item.0,
                    second_item.0
                );
            }
            remaining = rest;
        }
    }
    Ok(())
}

#[test]
fn a_secret_joined_with_any_value_is_denied_where_a_secret_is_denied()
-> proptest::test_runner::TestCaseResult {
    let mut policy = LivePolicy::new();
    let action = baseline_ticket().action;
    policy.configure(
        PolicyDigest::from_bytes([0x5A; 32]),
        PolicyRule {
            action,
            code: DecisionCode::Allowed,
        },
    );
    let others = [
        Taint::Clean,
        Taint::DerivedFromSecret,
        Taint::Secret,
        Taint::Random,
        Taint::TimeDependent,
    ];
    for secret in [Taint::Secret, Taint::DerivedFromSecret] {
        for other in others {
            for joined in [
                vb_core::join_taint(secret, other),
                vb_core::join_taint(other, secret),
            ] {
                let record = policy.evaluate(
                    baseline_ticket(),
                    PinnedAdmissionPolicy::Unverified,
                    b"input",
                    joined,
                )?;
                proptest::prop_assert_eq!(
                    record.outcome,
                    DecisionCode::Denied,
                    "{:?} with {:?}",
                    secret,
                    other
                );
            }
        }
    }
    Ok(())
}
