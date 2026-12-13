//! Unit tests for the scoped grant lifecycle (MASTER §77.10 modes).

use super::*;
use crate::action::compute_action_idempotency_key;
use crate::ids::{ActionId, RunId, SeqNo, StepIdx};

#[test]
fn grant_id_and_both_signature_halves_survive_wire_roundtrip() -> Result<(), postcard::Error> {
    let id = u64::MAX;
    let bytes = core::array::from_fn(|i| u8::try_from(i).map_or(0, core::convert::identity));
    let wire = postcard::to_allocvec(&(GrantId::new(id), GrantSignature::from_bytes(bytes)))?;
    let (decoded_id, signature): (GrantId, GrantSignature) = postcard::from_bytes(&wire)?;
    assert_eq!(decoded_id.get(), id);
    assert_eq!(signature.as_bytes(), bytes);
    Ok(())
}

fn issuer() -> ApproverId {
    ApproverId::new("grant-issuer".into()).unwrap()
}

fn subject() -> ApproverId {
    ApproverId::new("run-subject".into()).unwrap()
}

fn artifact() -> WorkflowDigest {
    WorkflowDigest::from_bytes([0x11u8; 32])
}

fn scope() -> CapabilityScopeSpec {
    CapabilityScopeSpec {
        namespace: 15,
        key: 29,
    }
}

fn scope_at(key: u64) -> CapabilityScopeSpec {
    CapabilityScopeSpec { namespace: 15, key }
}

fn capability() -> Capability {
    Capability::new("velvet.register.write".into(), ActionId::new(0))
}

fn receipt() -> GateDigest {
    GateDigest::from_bytes([0x22u8; 32])
}

fn ticket() -> ActionTicket {
    let run = RunId::new(7);
    let seq = SeqNo::new(3);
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

fn params() -> ScopedGrantParams {
    ScopedGrantParams {
        id: GrantId::new(9),
        issuer: issuer(),
        subject: subject(),
        capability: capability(),
        scope: scope(),
        mode: GrantAdmissionMode::StrictExact,
        issued_at: GrantTimeMs::new(1_000),
        expires_at: GrantTimeMs::new(2_000),
        delegable: false,
        delegated_from: None,
        revocation_epoch: RevocationEpoch::new(1),
        break_glass: false,
        approval_receipt: receipt(),
        signature: None,
    }
}

fn grant() -> ScopedGrant {
    ScopedGrant::issue(params(), artifact(), ticket()).unwrap()
}

fn ctx() -> GrantDispatchContext {
    GrantDispatchContext::new(
        artifact(),
        ticket(),
        scope(),
        issuer(),
        subject(),
        GrantTimeMs::new(1_500),
        RevocationEpoch::new(1),
        false,
    )
}

#[test]
fn issue_valid_grant_records_bindings() {
    let grant = grant();
    assert_eq!(grant.id, GrantId::new(9));
    assert_eq!(grant.issuer, issuer());
    assert_eq!(grant.subject, subject());
    assert_eq!(grant.artifact, artifact());
    assert_eq!(grant.ticket, ticket());
    assert_eq!(grant.capability, capability());
    assert_eq!(grant.scope, scope());
    assert!(matches!(grant.mode, GrantAdmissionMode::StrictExact));
    assert_eq!(grant.revocation_epoch, RevocationEpoch::new(1));
    assert!(!grant.break_glass);
    assert_eq!(grant.approval_receipt, receipt());
}

#[test]
fn issue_rejects_empty_window() {
    let mut empty = params();
    empty.issued_at = GrantTimeMs::new(2_000);
    empty.expires_at = GrantTimeMs::new(2_000);
    assert_eq!(
        ScopedGrant::issue(empty, artifact(), ticket()),
        Err(GrantError::EmptyWindow)
    );

    let mut inverted = params();
    inverted.issued_at = GrantTimeMs::new(3_000);
    inverted.expires_at = GrantTimeMs::new(2_000);
    assert_eq!(
        ScopedGrant::issue(inverted, artifact(), ticket()),
        Err(GrantError::EmptyWindow)
    );
}

#[test]
fn issue_rejects_missing_receipt() {
    let mut missing = params();
    missing.approval_receipt = GateDigest::from_bytes([0u8; 32]);
    assert_eq!(
        ScopedGrant::issue(missing, artifact(), ticket()),
        Err(GrantError::MissingApprovalReceipt)
    );
}

#[test]
fn issue_rejects_chained_issuance() {
    let mut chained = params();
    chained.delegated_from = Some(GrantId::new(1));
    assert_eq!(
        ScopedGrant::issue(chained, artifact(), ticket()),
        Err(GrantError::DelegationViolation)
    );
}

#[test]
fn issue_rejects_capability_action_mismatch() {
    let mut mismatched = params();
    mismatched.capability = Capability::new("velvet.register.write".into(), ActionId::new(4));
    assert_eq!(
        ScopedGrant::issue(mismatched, artifact(), ticket()),
        Err(GrantError::CapabilityMismatch)
    );
}

#[test]
fn issue_rejects_bad_ticket() {
    let mut bad_key = ticket();
    bad_key.idempotency_key = 0;
    assert_eq!(
        ScopedGrant::issue(params(), artifact(), bad_key),
        Err(GrantError::InvalidTicket)
    );

    let mut no_attempt = ticket();
    no_attempt.attempt = 0;
    assert_eq!(
        ScopedGrant::issue(params(), artifact(), no_attempt),
        Err(GrantError::InvalidTicket)
    );
}

#[test]
fn execute_ok_inside_window_and_at_issue_bound() {
    let grant = grant();
    assert_eq!(grant.verify_for_execute(&ctx(), &[]), Ok(()));

    let mut at_issue = ctx();
    at_issue.now_ms = GrantTimeMs::new(1_000);
    assert_eq!(grant.verify_for_execute(&at_issue, &[]), Ok(()));
}

#[test]
fn execute_rejects_expiry_bound_and_outside_window() {
    let grant = grant();

    let mut at_expiry = ctx();
    at_expiry.now_ms = GrantTimeMs::new(2_000);
    assert_eq!(
        grant.verify_for_execute(&at_expiry, &[]),
        Err(GrantError::Expired)
    );

    let mut early = ctx();
    early.now_ms = GrantTimeMs::new(999);
    assert_eq!(
        grant.verify_for_execute(&early, &[]),
        Err(GrantError::NotYetValid)
    );
}

#[test]
fn execute_rejects_each_binding_mismatch() {
    let grant = grant();

    let mut wrong_issuer = ctx();
    wrong_issuer.expected_issuer = ApproverId::new("other-issuer".into()).unwrap();
    assert_eq!(
        grant.verify_for_execute(&wrong_issuer, &[]),
        Err(GrantError::IssuerMismatch)
    );

    let mut wrong_subject = ctx();
    wrong_subject.expected_subject = ApproverId::new("other-subject".into()).unwrap();
    assert_eq!(
        grant.verify_for_execute(&wrong_subject, &[]),
        Err(GrantError::SubjectMismatch)
    );

    let mut wrong_artifact = ctx();
    wrong_artifact.artifact = WorkflowDigest::from_bytes([0x33u8; 32]);
    assert_eq!(
        grant.verify_for_execute(&wrong_artifact, &[]),
        Err(GrantError::ArtifactMismatch)
    );

    let mut wrong_ticket = ctx();
    let mut other = ticket();
    other.seq = SeqNo::new(4);
    wrong_ticket.ticket = other;
    assert_eq!(
        grant.verify_for_execute(&wrong_ticket, &[]),
        Err(GrantError::TicketMismatch)
    );

    // Approval for scope A cannot broaden to scope B.
    let mut broad_scope = ctx();
    broad_scope.declared_scope = CapabilityScopeSpec {
        namespace: 15,
        key: 30,
    };
    assert_eq!(
        grant.verify_for_execute(&broad_scope, &[]),
        Err(GrantError::ScopeMismatch)
    );
}

#[test]
fn execute_rejects_revocation_epoch_and_revoked_id() {
    let grant = grant();

    let mut future_epoch = ctx();
    future_epoch.min_epoch = RevocationEpoch::new(2);
    assert_eq!(
        grant.verify_for_execute(&future_epoch, &[]),
        Err(GrantError::StaleEpoch)
    );

    assert_eq!(
        grant.verify_for_execute(&ctx(), &[GrantId::new(9)]),
        Err(GrantError::Revoked)
    );
    assert!(grant.verify_for_execute(&ctx(), &[GrantId::new(8)]).is_ok());
}

#[test]
fn execute_rejects_oversized_revocation_view() {
    let grant = grant();
    let oversized = vec![GrantId::new(0); MAX_REVOKED_IDS + 1];
    assert_eq!(
        grant.verify_for_execute(&ctx(), &oversized),
        Err(GrantError::TooManyRevokedIds)
    );
}

#[test]
fn reconcile_ignores_expiry_and_revocation() {
    let grant = grant();

    let mut expired = ctx();
    expired.now_ms = GrantTimeMs::new(9_999);
    expired.min_epoch = RevocationEpoch::new(99);
    assert!(grant.verify_for_reconcile(&expired).is_ok());
    assert_eq!(
        grant.verify_for_execute(&expired, &[GrantId::new(9)]),
        Err(GrantError::Expired)
    );
}

#[test]
fn grant_postcard_roundtrip_is_stable() -> Result<(), Box<dyn std::error::Error>> {
    let grant = grant();
    assert_eq!(grant.clone().authority(), grant.authority());
    assert_eq!(grant.verify_for_execute(&ctx(), &[]), Ok(()));
    let bytes = postcard::to_allocvec(&grant)?;
    let decoded: ScopedGrant = postcard::from_bytes(&bytes)?;
    assert_eq!(postcard::to_allocvec(&decoded)?, bytes);
    assert_eq!(decoded.authority(), super::ScopedGrantAuthority::Untrusted);
    assert_eq!(decoded.id, grant.id);
    assert_eq!(decoded.ticket, grant.ticket);
    assert_eq!(decoded.scope, grant.scope);
    assert_eq!(
        decoded.verify_for_execute(&ctx(), &[]),
        Err(GrantError::UntrustedAuthority)
    );

    let mut expired = ctx();
    expired.now_ms = GrantTimeMs::new(2_000);
    assert_eq!(
        decoded.verify_for_execute(&expired, &[]),
        Err(GrantError::Expired)
    );
    Ok(())
}

fn grant_with_mode(mode: GrantAdmissionMode) -> ScopedGrant {
    let mut issued = params();
    issued.mode = mode;
    ScopedGrant::issue(issued, artifact(), ticket()).unwrap()
}

#[test]
fn grant_scope_admits_matrix_covers_all_modes() {
    let a = scope_at(29);
    let b = scope_at(30);
    let cases: [(
        &[CapabilityScopeSpec],
        &[CapabilityScopeSpec],
        bool,
        bool,
        bool,
        bool,
    ); 10] = [
        (&[a], &[a], false, true, true, true),
        (&[a], &[a], true, true, true, true),
        (&[b, a], &[a, b], false, true, true, true),
        (&[a], &[a, b], false, false, false, false),
        (&[a], &[a, b], true, false, true, false),
        (&[a, b], &[a], false, false, false, true),
        (&[a, b], &[a], true, false, false, true),
        (&[a], &[b], false, false, false, false),
        (&[], &[a], false, false, false, false),
        (&[], &[a], true, false, true, false),
    ];
    for (granted, required, suspend, exact, narrow, prod) in cases {
        assert_eq!(
            super::verify::grant_scope_admits(
                GrantAdmissionMode::StrictExact,
                granted,
                required,
                suspend
            ),
            exact
        );
        assert_eq!(
            super::verify::grant_scope_admits(
                GrantAdmissionMode::StrictNarrow,
                granted,
                required,
                suspend
            ),
            narrow
        );
        assert_eq!(
            super::verify::grant_scope_admits(
                GrantAdmissionMode::ProdDefault,
                granted,
                required,
                suspend
            ),
            prod
        );
    }
}

#[test]
fn issue_records_strict_narrow_and_prod_default_modes() {
    let narrow = grant_with_mode(GrantAdmissionMode::StrictNarrow);
    assert!(matches!(narrow.mode, GrantAdmissionMode::StrictNarrow));
    let bytes = postcard::to_allocvec(&narrow).unwrap();
    let decoded: ScopedGrant = postcard::from_bytes(&bytes).unwrap();
    assert!(matches!(decoded.mode, GrantAdmissionMode::StrictNarrow));

    let prod = grant_with_mode(GrantAdmissionMode::ProdDefault);
    assert!(matches!(prod.mode, GrantAdmissionMode::ProdDefault));
}

#[test]
fn execute_admits_equal_scope_under_narrow_and_prod_default() {
    let narrow = grant_with_mode(GrantAdmissionMode::StrictNarrow);
    assert!(narrow.verify_for_execute(&ctx(), &[]).is_ok());

    let prod = grant_with_mode(GrantAdmissionMode::ProdDefault);
    assert!(prod.verify_for_execute(&ctx(), &[]).is_ok());
}

#[test]
fn execute_rejects_mismatched_scope_under_narrow_with_or_without_suspend() {
    let narrow = grant_with_mode(GrantAdmissionMode::StrictNarrow);

    let mut declared_other = ctx();
    declared_other.declared_scope = scope_at(30);
    assert_eq!(
        narrow.verify_for_execute(&declared_other, &[]),
        Err(GrantError::ScopeMismatch)
    );

    let mut suspending = ctx();
    suspending.declared_scope = scope_at(30);
    suspending.can_suspend_at_missing_grant_gates = true;
    assert_eq!(
        narrow.verify_for_execute(&suspending, &[]),
        Err(GrantError::ScopeMismatch)
    );
}

#[test]
fn execute_rejects_mismatched_scope_under_prod_default() {
    let prod = grant_with_mode(GrantAdmissionMode::ProdDefault);
    let mut declared_other = ctx();
    declared_other.declared_scope = scope_at(30);
    assert_eq!(
        prod.verify_for_execute(&declared_other, &[]),
        Err(GrantError::ScopeMismatch)
    );
}

#[test]
fn grant_scope_admits_rejects_duplicate_element_bypass() {
    let a = scope_at(29);
    let b = scope_at(30);
    // Duplicate [a, a] has the same length as [a, b] and is a subset of [a, b],
    // but does NOT cover b — must be rejected under StrictExact and non-suspending StrictNarrow.
    assert!(!super::verify::grant_scope_admits(
        GrantAdmissionMode::StrictExact,
        &[a, a],
        &[a, b],
        false,
    ));
    assert!(!super::verify::grant_scope_admits(
        GrantAdmissionMode::StrictNarrow,
        &[a, a],
        &[a, b],
        false,
    ));
    assert!(super::verify::grant_scope_admits(
        GrantAdmissionMode::StrictNarrow,
        &[a, a],
        &[a, b],
        true,
    ));
    assert!(!super::verify::grant_scope_admits(
        GrantAdmissionMode::ProdDefault,
        &[a, a],
        &[a, b],
        false,
    ));
    // Equal sets with duplicate representation still compare equal as sets.
    assert!(super::verify::grant_scope_admits(
        GrantAdmissionMode::StrictExact,
        &[a, a],
        &[a],
        false,
    ));
}

fn bound_approval_receipt() -> Result<BoundApprovalReceipt, String> {
    use crate::manual_gate::{
        ApprovalReceipt, ApproverRole, GateBinding, GateDecision, GateId, OpeningSeq,
        OperatorTrust, RiskClass, SeparationOfDuties,
    };

    let approver = ApproverId::new(String::from("approver-1")).ok_or("invalid approver")?;
    let requester = ApproverId::new(String::from("requester-1")).ok_or("invalid requester")?;
    let role = ApproverRole::new(String::from("deploy-approver")).ok_or("invalid role")?;
    let v1_receipt = ApprovalReceipt::bind(
        GateId::new(1),
        ticket().run,
        GateDecision::Approve,
        approver,
        GateDigest::from_bytes([0x44u8; 32]),
        GateDigest::from_bytes([0x55u8; 32]),
        1_000,
        GateDigest::from_bytes([0x66u8; 32]),
    )
    .ok_or("failed to bind approval receipt")?;

    Ok(BoundApprovalReceipt {
        receipt: v1_receipt,
        action: ticket().action,
        requester,
        approver_role: role,
        risk: RiskClass::High,
        separation: SeparationOfDuties::DistinctFromRequester,
        binding: GateBinding {
            artifact_digest: GateDigest::from_bytes(artifact().as_bytes()),
            policy_digest: GateDigest::from_bytes([0x77u8; 32]),
            input_digest: GateDigest::from_bytes([0x88u8; 32]),
            attempt: ticket().run_attempt,
        },
        opening_seq: OpeningSeq::new(1),
        operator_trust: OperatorTrust::InProcessCaller,
        digest: receipt(),
    })
}

#[test]
fn execute_accepts_bound_gate_grant_with_matching_receipt_digest() -> Result<(), String> {
    let approval = bound_approval_receipt()?;
    let bound = ScopedGrant::issue_for_bound_gate(params(), artifact(), ticket(), &approval)
        .map_err(|e| e.to_string())?;
    assert_eq!(
        bound.authority(),
        ScopedGrantAuthority::BoundGate {
            receipt_digest: approval.digest,
        }
    );
    assert_eq!(bound.verify_for_execute(&ctx(), &[]), Ok(()));
    Ok(())
}

#[test]
fn execute_rejects_bound_gate_grant_with_tampered_approval_receipt() -> Result<(), String> {
    let approval = bound_approval_receipt()?;
    let mut bound = ScopedGrant::issue_for_bound_gate(params(), artifact(), ticket(), &approval)
        .map_err(|e| e.to_string())?;
    bound.approval_receipt = GateDigest::from_bytes([0x99u8; 32]);
    assert_eq!(
        bound.verify_for_execute(&ctx(), &[]),
        Err(GrantError::GateReceiptMismatch)
    );
    Ok(())
}

#[test]
fn issue_and_verify_reject_whitespace_only_capability_name() {
    let mut blank = params();
    blank.capability = Capability::new(Box::from("   "), ActionId::new(0));
    assert_eq!(
        ScopedGrant::issue(blank, artifact(), ticket()),
        Err(GrantError::EmptyCapability)
    );

    let mut mutated = grant();
    mutated.capability = Capability::new(Box::from("\t "), ActionId::new(0));
    assert_eq!(
        mutated.verify_for_execute(&ctx(), &[]),
        Err(GrantError::EmptyCapability)
    );
    assert_eq!(
        mutated.verify_for_reconcile(&ctx()),
        Err(GrantError::EmptyCapability)
    );
}

#[test]
fn verify_identity_rejects_invalid_ticket_and_empty_window() {
    let mut zero_attempt_ticket = ticket();
    zero_attempt_ticket.attempt = 0;
    let mut mutated_ticket = grant();
    mutated_ticket.ticket = zero_attempt_ticket;
    let mut matching_ctx = ctx();
    matching_ctx.ticket = zero_attempt_ticket;
    assert_eq!(
        mutated_ticket.verify_for_reconcile(&matching_ctx),
        Err(GrantError::InvalidTicket)
    );
    assert_eq!(
        mutated_ticket.verify_for_execute(&matching_ctx, &[]),
        Err(GrantError::InvalidTicket)
    );

    let mut bad_key_ticket = ticket();
    bad_key_ticket.idempotency_key = 0;
    let mut mutated_key = grant();
    mutated_key.ticket = bad_key_ticket;
    let mut bad_key_ctx = ctx();
    bad_key_ctx.ticket = bad_key_ticket;
    assert_eq!(
        mutated_key.verify_for_reconcile(&bad_key_ctx),
        Err(GrantError::InvalidTicket)
    );

    let mut empty_window = grant();
    empty_window.issued_at = GrantTimeMs::new(2_000);
    empty_window.expires_at = GrantTimeMs::new(2_000);
    assert_eq!(
        empty_window.verify_for_reconcile(&ctx()),
        Err(GrantError::EmptyWindow)
    );
    assert_eq!(
        empty_window.verify_for_execute(&ctx(), &[]),
        Err(GrantError::EmptyWindow)
    );
}

#[test]
fn issue_for_bound_gate_rejects_malformed_approval_receipt() {
    use crate::manual_gate::{
        ApprovalReceipt, ApproverRole, GateBinding, GateDecision, GateId, OpeningSeq,
        OperatorTrust, RiskClass, SeparationOfDuties,
    };

    let base = BoundApprovalReceipt {
        receipt: ApprovalReceipt {
            gate: GateId::new(1),
            run: ticket().run,
            decision: GateDecision::Approve,
            approver: ApproverId {
                value: String::from("approver-1"),
            },
            evidence_bundle_digest: GateDigest::from_bytes([0x44u8; 32]),
            prompt_digest: GateDigest::from_bytes([0x55u8; 32]),
            decided_at_ms: 1_000,
            digest: GateDigest::from_bytes([0x66u8; 32]),
        },
        action: ticket().action,
        requester: ApproverId {
            value: String::from("requester-1"),
        },
        approver_role: ApproverRole {
            name: String::from("deploy-approver"),
        },
        risk: RiskClass::High,
        separation: SeparationOfDuties::DistinctFromRequester,
        binding: GateBinding {
            artifact_digest: GateDigest::from_bytes(artifact().as_bytes()),
            policy_digest: GateDigest::from_bytes([0x77u8; 32]),
            input_digest: GateDigest::from_bytes([0x88u8; 32]),
            attempt: ticket().run_attempt,
        },
        opening_seq: OpeningSeq::new(1),
        operator_trust: OperatorTrust::InProcessCaller,
        digest: receipt(),
    };

    let mut zero_gate = base.clone();
    zero_gate.receipt.gate = GateId::new(0);
    assert_eq!(
        ScopedGrant::issue_for_bound_gate(params(), artifact(), ticket(), &zero_gate),
        Err(GrantError::GateReceiptMismatch)
    );

    let mut zero_v1_digest = base.clone();
    zero_v1_digest.receipt.digest = GateDigest::ZERO;
    assert_eq!(
        ScopedGrant::issue_for_bound_gate(params(), artifact(), ticket(), &zero_v1_digest),
        Err(GrantError::GateReceiptMismatch)
    );

    let mut blank_approver = base.clone();
    blank_approver.receipt.approver = ApproverId {
        value: String::from("  "),
    };
    assert_eq!(
        ScopedGrant::issue_for_bound_gate(params(), artifact(), ticket(), &blank_approver),
        Err(GrantError::GateReceiptMismatch)
    );

    let mut blank_requester = base.clone();
    blank_requester.requester = ApproverId {
        value: String::from("  "),
    };
    assert_eq!(
        ScopedGrant::issue_for_bound_gate(params(), artifact(), ticket(), &blank_requester),
        Err(GrantError::GateReceiptMismatch)
    );

    let mut blank_role = base;
    blank_role.approver_role = ApproverRole {
        name: String::from("  "),
    };
    assert_eq!(
        ScopedGrant::issue_for_bound_gate(params(), artifact(), ticket(), &blank_role),
        Err(GrantError::GateReceiptMismatch)
    );
}
