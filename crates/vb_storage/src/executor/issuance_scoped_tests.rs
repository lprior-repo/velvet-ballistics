use super::issuance_test_support::*;
use crate::executor::ExecutorError;
use vb_core::action::compute_action_idempotency_key;
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};
use vb_core::manual_gate::{ApproverId, GateDigest};
use vb_core::{
    ActionTicket, GrantAdmissionMode, GrantId, GrantTimeMs, RevocationEpoch, RuntimePolicy,
    ScopedGrantParams,
};

fn ticket() -> ActionTicket {
    let run = RunId::new(41);
    let seq = SeqNo::new(1);
    let action = ActionId::new(0);
    ActionTicket {
        run,
        step: StepIdx::new(1),
        seq,
        action,
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_action_idempotency_key(run, 1, seq, action),
        capacity: 2,
        fencing_token: 0,
    }
}

fn params() -> Result<ScopedGrantParams, Box<dyn std::error::Error>> {
    let issuer = ApproverId::new("grant-issuer".into()).ok_or("bad issuer")?;
    let subject = ApproverId::new("run-subject".into()).ok_or("bad subject")?;
    Ok(ScopedGrantParams {
        id: GrantId::new(5),
        issuer,
        subject,
        capability: vb_core::Capability::new("velvet.register.write".into(), ActionId::new(0)),
        scope: register_scope(),
        mode: GrantAdmissionMode::StrictExact,
        issued_at: GrantTimeMs::new(1_000),
        expires_at: GrantTimeMs::new(2_000),
        delegable: false,
        delegated_from: None,
        revocation_epoch: RevocationEpoch::new(1),
        break_glass: false,
        approval_receipt: GateDigest::from_bytes([0x22u8; 32]),
        signature: None,
    })
}

#[test]
fn scoped_issuance_binds_exact_declarations() -> TestResult {
    let fixture = PackedFixture::new()?;
    let (_dir, journal) = open_test_journal()?;
    let artifact = fixture.submit(&journal, RuntimePolicy::Strict)?;
    let register = fixture
        .catalog
        .issue_register_grant(&artifact, ticket(), register_scope())?;
    let scoped = fixture
        .catalog
        .issue_scoped_grant(&artifact, &register, params()?)?;
    check_assert_eq!(scoped.artifact, artifact.digest);
    check_assert_eq!(scoped.ticket, ticket());
    check_assert_eq!(scoped.capability, params()?.capability);
    check_assert_eq!(scoped.scope, register_scope());
    check_assert_eq!(
        scoped.scope,
        fixture
            .catalog
            .declared_scope(&artifact, ActionId::new(0))?
    );
    Ok(())
}

#[test]
fn scoped_issuance_rejects_overgrant_scope() -> TestResult {
    let fixture = PackedFixture::new()?;
    let (_dir, journal) = open_test_journal()?;
    let artifact = fixture.submit(&journal, RuntimePolicy::Strict)?;
    let register = fixture
        .catalog
        .issue_register_grant(&artifact, ticket(), register_scope())?;
    let mut overgrant = params()?;
    overgrant.scope = vb_core::action_pack::CapabilityScopeSpec {
        namespace: 15,
        key: 30,
    };
    let result = fixture
        .catalog
        .issue_scoped_grant(&artifact, &register, overgrant);
    check_condition!(
        matches!(result, Err(ExecutorError::Unauthorized)),
        "expected Unauthorized for overgrant scope, got: {result:?}"
    );
    Ok(())
}

#[test]
fn scoped_issuance_rejects_foreign_capability() -> TestResult {
    let fixture = PackedFixture::new()?;
    let (_dir, journal) = open_test_journal()?;
    let artifact = fixture.submit(&journal, RuntimePolicy::Strict)?;
    let register = fixture
        .catalog
        .issue_register_grant(&artifact, ticket(), register_scope())?;
    let mut foreign = params()?;
    foreign.capability = vb_core::Capability::new("velvet.other.write".into(), ActionId::new(0));
    let result = fixture
        .catalog
        .issue_scoped_grant(&artifact, &register, foreign);
    check_condition!(
        matches!(result, Err(ExecutorError::Unauthorized)),
        "expected Unauthorized for foreign capability, got: {result:?}"
    );
    Ok(())
}

#[test]
fn scoped_issuance_rejects_foreign_register_grant() -> TestResult {
    let fixture = PackedFixture::new()?;
    let (_dir, journal) = open_test_journal()?;
    let first = fixture.submit(&journal, RuntimePolicy::Strict)?;
    let second = fixture.submit(&journal, RuntimePolicy::Strict)?;
    check_assert_ne!(first.digest, second.digest);
    let foreign = fixture
        .catalog
        .issue_register_grant(&second, ticket(), register_scope())?;
    let result = fixture
        .catalog
        .issue_scoped_grant(&first, &foreign, params()?);
    check_condition!(
        matches!(result, Err(ExecutorError::Unauthorized)),
        "expected Unauthorized for foreign register grant, got: {result:?}"
    );
    Ok(())
}

#[test]
fn scoped_issuance_rejects_tampered_artifact_capabilities() -> TestResult {
    let fixture = PackedFixture::new()?;
    let (_dir, journal) = open_test_journal()?;
    let mut artifact = fixture.submit(&journal, RuntimePolicy::Strict)?;
    let register = fixture
        .catalog
        .issue_register_grant(&artifact, ticket(), register_scope())?;
    let forged_cap = vb_core::Capability::new("velvet.forged.write".into(), ActionId::new(0));
    let first_contract = artifact
        .action_contracts
        .first_mut()
        .ok_or("missing action contract")?;
    first_contract.required_capabilities = vec![forged_cap.clone()].into_boxed_slice();
    let mut forged_params = params()?;
    forged_params.capability = forged_cap;
    let result = fixture
        .catalog
        .issue_scoped_grant(&artifact, &register, forged_params);
    check_condition!(
        matches!(result, Err(ExecutorError::PackMismatch)),
        "expected PackMismatch for tampered artifact, got: {result:?}"
    );
    Ok(())
}

#[test]
fn register_grant_rejects_zero_run_attempt() -> TestResult {
    let fixture = PackedFixture::new()?;
    let (_dir, journal) = open_test_journal()?;
    let artifact = fixture.submit(&journal, RuntimePolicy::Strict)?;
    let mut zero_run_ticket = ticket();
    zero_run_ticket.run_attempt = 0;
    zero_run_ticket.idempotency_key = compute_action_idempotency_key(
        zero_run_ticket.run,
        0,
        zero_run_ticket.seq,
        zero_run_ticket.action,
    );
    let result = fixture
        .catalog
        .issue_register_grant(&artifact, zero_run_ticket, register_scope());
    check_condition!(
        matches!(result, Err(ExecutorError::InvalidTicket)),
        "expected InvalidTicket for zero run_attempt, got: {result:?}"
    );
    Ok(())
}
