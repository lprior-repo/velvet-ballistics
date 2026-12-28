use super::*;
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};
use vb_core::policy::CurrentPolicyIdentity;

fn test_ticket(action: u16) -> ActionTicket {
    ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(0),
        seq: SeqNo::new(0),
        action: ActionId::new(action),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 10,
        fencing_token: 0,
    }
}

fn test_digest() -> PolicyDigest {
    PolicyDigest::from_bytes([
        0xAB, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0xCD,
    ])
}

#[test]
fn unconfigured_deny() -> proptest::test_runner::TestCaseResult {
    let policy = LivePolicy::new();
    let ticket = test_ticket(0);
    let record = policy.evaluate(
        ticket,
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Clean,
    )?;
    proptest::prop_assert_eq!(record.outcome, DecisionCode::Denied);
    proptest::prop_assert_eq!(record.layer, PolicyLayer::Live);
    proptest::prop_assert!(
        matches!(record.current_live, CurrentPolicyIdentity::Unconfigured),
        "expected unconfigured live identity"
    );
    Ok(())
}

#[test]
fn explicit_permit() -> proptest::test_runner::TestCaseResult {
    let mut policy = LivePolicy::new();
    policy.configure(
        test_digest(),
        PolicyRule {
            action: ActionId::new(5),
            code: DecisionCode::Allowed,
        },
    );

    let ticket = test_ticket(5);
    let record = policy.evaluate(
        ticket,
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Clean,
    )?;
    proptest::prop_assert_eq!(record.outcome, DecisionCode::Allowed);
    proptest::prop_assert_eq!(record.layer, PolicyLayer::Live);
    Ok(())
}

#[test]
fn explicit_deny() -> proptest::test_runner::TestCaseResult {
    let mut policy = LivePolicy::new();
    policy.configure(
        test_digest(),
        PolicyRule {
            action: ActionId::new(5),
            code: DecisionCode::Denied,
        },
    );

    let ticket = test_ticket(5);
    let record = policy.evaluate(
        ticket,
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Clean,
    )?;
    proptest::prop_assert_eq!(record.outcome, DecisionCode::Denied);
    proptest::prop_assert_eq!(record.layer, PolicyLayer::Live);
    Ok(())
}

#[test]
fn explicit_suspend() -> proptest::test_runner::TestCaseResult {
    let mut policy = LivePolicy::new();
    policy.configure(
        test_digest(),
        PolicyRule {
            action: ActionId::new(5),
            code: DecisionCode::Suspended,
        },
    );

    let ticket = test_ticket(5);
    let record = policy.evaluate(
        ticket,
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Clean,
    )?;
    proptest::prop_assert_eq!(record.outcome, DecisionCode::Suspended);
    proptest::prop_assert_eq!(record.layer, PolicyLayer::Live);
    Ok(())
}

#[test]
fn unknown_action_deny() -> proptest::test_runner::TestCaseResult {
    let mut policy = LivePolicy::new();
    policy.configure(
        test_digest(),
        PolicyRule {
            action: ActionId::new(5),
            code: DecisionCode::Allowed,
        },
    );

    let ticket = test_ticket(99);
    let record = policy.evaluate(
        ticket,
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Clean,
    )?;
    proptest::prop_assert_eq!(record.outcome, DecisionCode::Denied);
    Ok(())
}

#[test]
fn emergency_overlay_denies_all() -> proptest::test_runner::TestCaseResult {
    let mut policy = LivePolicy::new();
    policy.configure(
        test_digest(),
        PolicyRule {
            action: ActionId::new(5),
            code: DecisionCode::Allowed,
        },
    );
    policy.activate_emergency_deny();

    let ticket = test_ticket(5);
    let record = policy.evaluate(
        ticket,
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Clean,
    )?;
    proptest::prop_assert_eq!(record.outcome, DecisionCode::Denied);
    proptest::prop_assert_eq!(record.layer, PolicyLayer::Emergency);
    proptest::prop_assert_eq!(record.emergency_influence, InfluenceState::Active);
    Ok(())
}

#[test]
fn overlay_remains_restrictive_after_configure() -> proptest::test_runner::TestCaseResult {
    let mut policy = LivePolicy::new();
    policy.activate_emergency_deny();

    policy.configure(
        test_digest(),
        PolicyRule {
            action: ActionId::new(5),
            code: DecisionCode::Allowed,
        },
    );

    let ticket = test_ticket(5);
    let record = policy.evaluate(
        ticket,
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Clean,
    )?;
    proptest::prop_assert_eq!(record.outcome, DecisionCode::Denied);
    proptest::prop_assert_eq!(record.layer, PolicyLayer::Emergency);
    Ok(())
}

#[test]
fn decision_record_preserves_ticket_identity() -> proptest::test_runner::TestCaseResult {
    let policy = LivePolicy::new();
    let expected_ticket = ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(2),
        seq: SeqNo::new(3),
        action: ActionId::new(42),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 12345,
        capacity: 10,
        fencing_token: 0,
    };
    let record = policy.evaluate(
        expected_ticket,
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Clean,
    )?;
    proptest::prop_assert_eq!(record.ticket, expected_ticket);
    Ok(())
}

#[test]
fn decision_record_preserves_policy_identities() -> proptest::test_runner::TestCaseResult {
    let admission_digest = PolicyDigest::from_bytes([
        0x11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0x12,
    ]);
    let live_digest = PolicyDigest::from_bytes([
        0x21, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0x22,
    ]);
    let admission = PinnedAdmissionPolicy::Artifact(admission_digest);
    let mut policy = LivePolicy::new();
    policy.configure(
        live_digest,
        PolicyRule {
            action: ActionId::new(0),
            code: DecisionCode::Allowed,
        },
    );

    let ticket = test_ticket(0);
    let record = policy.evaluate(ticket, admission, b"input", Taint::Clean)?;

    proptest::prop_assert_eq!(
        record.admission,
        PinnedAdmissionPolicy::Artifact(admission_digest)
    );
    proptest::prop_assert!(
        matches!(record.current_live, CurrentPolicyIdentity::Configured { digest } if digest == live_digest),
        "expected configured live identity with live_digest"
    );
    Ok(())
}

#[test]
fn changing_ticket_field_changes_digest() -> proptest::test_runner::TestCaseResult {
    let policy = LivePolicy::new();

    let t1 = test_ticket(0);
    let r1 = policy.evaluate(
        t1,
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Clean,
    )?;

    let t2 = test_ticket(1);
    let r2 = policy.evaluate(
        t2,
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Clean,
    )?;

    proptest::prop_assert_ne!(r1.input_digest, r2.input_digest);
    proptest::prop_assert_eq!(r1.ticket.action, ActionId::new(0));
    proptest::prop_assert_eq!(r2.ticket.action, ActionId::new(1));
    Ok(())
}

#[test]
fn changing_taint_changes_digest() -> proptest::test_runner::TestCaseResult {
    let policy = LivePolicy::new();
    let ticket = test_ticket(0);

    let r1 = policy.evaluate(
        ticket,
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Clean,
    )?;
    let r2 = policy.evaluate(
        ticket,
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Secret,
    )?;

    proptest::prop_assert_ne!(r1.input_digest, r2.input_digest);
    proptest::prop_assert_eq!(r1.taint, Taint::Clean);
    proptest::prop_assert_eq!(r2.taint, Taint::Secret);
    Ok(())
}

#[test]
fn missing_admission_distinguishable_from_artifact() -> proptest::test_runner::TestCaseResult {
    let p1 = LivePolicy::new();
    let r1 = p1.evaluate(
        test_ticket(0),
        PinnedAdmissionPolicy::Unverified,
        b"input",
        Taint::Clean,
    )?;
    proptest::prop_assert!(matches!(r1.admission, PinnedAdmissionPolicy::Unverified));

    let p2 = LivePolicy::new();
    let r2 = p2.evaluate(
        test_ticket(0),
        PinnedAdmissionPolicy::Artifact(test_digest()),
        b"input",
        Taint::Clean,
    )?;
    proptest::prop_assert!(matches!(r2.admission, PinnedAdmissionPolicy::Artifact(_)));
    Ok(())
}

proptest::proptest! {
    #[test]
    fn slice_d_policy_wire(payload in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..256),
        run: u64, step: u16, seq: u64, action: u16, epoch: u16, attempt: u16, key: u128, capacity: u16,
        byte in 0..5u8) {
        let taint = match byte {
            0 => Taint::Clean,
            1 => Taint::DerivedFromSecret,
            2 => Taint::Secret,
            3 => Taint::Random,
            _ => Taint::TimeDependent,
        };
        let ticket = ActionTicket {
            run: RunId::new(run), step: StepIdx::new(step), seq: SeqNo::new(seq),
            run_attempt: epoch, attempt, idempotency_key: key, capacity, ..test_ticket(action)
        };
        let wire = [b"velvet-ballistics:policy:input:".as_slice(), &payload,
            b"velvet-ballistics:policy:taint:", &[byte], b"velvet-ballistics:policy:ticket:run:",
            &run.to_be_bytes(), b"step:", &step.to_be_bytes(), b"seq:", &seq.to_be_bytes(),
            b"action:", &action.to_be_bytes(), b"run_attempt:", &epoch.to_be_bytes(),
            b"attempt:", &attempt.to_be_bytes(), b"key:", &key.to_be_bytes(),
            b"capacity:", &capacity.to_be_bytes()].concat();
        let digest = compute_input_digest(&payload, taint, ticket)?;
        proptest::prop_assert_eq!(digest.as_bytes(), *blake3::hash(&wire).as_bytes());
    }
}
