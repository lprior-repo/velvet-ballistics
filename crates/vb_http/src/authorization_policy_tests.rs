use super::*;
use crate::{DecodeLimits, HttpLimits, RepositoryRef};
use std::net::SocketAddr;
use std::time::Duration;

fn action(
    repository: &str,
    peer: u8,
    bytes: usize,
) -> Result<WorkflowCountAction, Box<dyn std::error::Error>> {
    Ok(WorkflowCountAction::new(
        &RepositoryRef::new("owner", repository)?,
        SocketAddr::from(([1, 1, 1, peer], 443)),
        HttpLimits::new(bytes, 1024, Duration::from_secs(1))?,
        DecodeLimits::new(1024, 8, 128, 128)?,
    )?)
}

fn fixture()
-> Result<(WorkflowCountAction, HttpDeclarationV1, HttpRequestPolicy), Box<dyn std::error::Error>> {
    let action = action("repo", 1, 1024)?;
    let declaration = HttpDeclarationV1 {
        version: 1,
        id: GrantId::new(7),
        artifact: WorkflowDigest::from_bytes([1; 32]),
        action: ActionId::new(3),
        request: action.request_digest()?,
        issuer: ApproverId::new("issuer".to_owned()).ok_or("invalid issuer")?,
        subject: ApproverId::new("subject".to_owned()).ok_or("invalid subject")?,
        issued_at: GrantTimeMs::new(100),
        expires_at: GrantTimeMs::new(200),
        revocation_epoch: RevocationEpoch::new(2),
    };
    let policy = HttpRequestPolicy {
        artifact: declaration.artifact,
        action: declaration.action,
        request: declaration.request,
        expected_issuer: declaration.issuer.clone(),
        expected_subject: declaration.subject.clone(),
        now: GrantTimeMs::new(100),
        min_epoch: RevocationEpoch::new(2),
        max_lifetime_ms: NonZeroU64::new(100).ok_or("zero lifetime")?,
    };
    Ok((action, declaration, policy))
}

#[test]
fn exact_declaration_is_checked_only_at_supplied_time() -> proptest::test_runner::TestCaseResult {
    let (action, declaration, mut policy) = fixture().map_err(crate::fixture_error)?;
    for now in [100, 199] {
        policy.now = GrantTimeMs::new(now);
        let checked = ValidatedHttpDeclaration::check(declaration.clone(), &policy, &action, &[])
            .map_err(crate::fixture_error)?;
        proptest::prop_assert_eq!(checked.declaration(), &declaration);
        proptest::prop_assert_eq!(checked.checked_at(), policy.now);
    }
    for now in [99, 200, u64::MAX] {
        policy.now = GrantTimeMs::new(now);
        proptest::prop_assert_eq!(
            ValidatedHttpDeclaration::check(declaration.clone(), &policy, &action, &[]).err(),
            Some(DeclarationRejection::Time)
        );
    }
    Ok(())
}

#[test]
fn exact_identity_version_and_request_are_required() -> proptest::test_runner::TestCaseResult {
    let (action, declaration, policy) = fixture().map_err(crate::fixture_error)?;
    let mut changed = declaration.clone();
    changed.version = 2;
    proptest::prop_assert_eq!(
        ValidatedHttpDeclaration::check(changed, &policy, &action, &[]).err(),
        Some(DeclarationRejection::Version)
    );
    let mut changed = declaration.clone();
    changed.artifact = WorkflowDigest::from_bytes([9; 32]);
    proptest::prop_assert_eq!(
        ValidatedHttpDeclaration::check(changed, &policy, &action, &[]).err(),
        Some(DeclarationRejection::Invocation)
    );
    let mut changed = declaration.clone();
    changed.action = ActionId::new(4);
    proptest::prop_assert_eq!(
        ValidatedHttpDeclaration::check(changed, &policy, &action, &[]).err(),
        Some(DeclarationRejection::Invocation)
    );
    let mut changed = declaration.clone();
    changed.issuer.value = "foreign".to_owned();
    proptest::prop_assert_eq!(
        ValidatedHttpDeclaration::check(changed, &policy, &action, &[]).err(),
        Some(DeclarationRejection::Identity)
    );
    let mut changed = declaration.clone();
    changed.subject.value = "foreign".to_owned();
    proptest::prop_assert_eq!(
        ValidatedHttpDeclaration::check(changed, &policy, &action, &[]).err(),
        Some(DeclarationRejection::Identity)
    );
    let mut changed = declaration;
    changed.request = RequestDigest::from_digest(WorkflowDigest::from_bytes([9; 32]));
    proptest::prop_assert_eq!(
        ValidatedHttpDeclaration::check(changed, &policy, &action, &[]).err(),
        Some(DeclarationRejection::Request)
    );
    Ok(())
}

#[test]
fn matching_malformed_identities_do_not_validate() -> proptest::test_runner::TestCaseResult {
    let (action, mut declaration, mut policy) = fixture().map_err(crate::fixture_error)?;
    declaration.issuer.value.clear();
    policy.expected_issuer.value.clear();
    proptest::prop_assert_eq!(
        ValidatedHttpDeclaration::check(declaration, &policy, &action, &[]).err(),
        Some(DeclarationRejection::Identity)
    );
    let (action, mut declaration, mut policy) = fixture().map_err(crate::fixture_error)?;
    declaration.subject.value = "x".repeat(4096);
    policy.expected_subject = declaration.subject.clone();
    proptest::prop_assert_eq!(
        ValidatedHttpDeclaration::check(declaration, &policy, &action, &[]).err(),
        Some(DeclarationRejection::Identity)
    );
    Ok(())
}

#[test]
fn finite_window_and_current_revocation_are_required() -> proptest::test_runner::TestCaseResult {
    let (action, declaration, mut policy) = fixture().map_err(crate::fixture_error)?;
    for expires in [99, 100, 201, u64::MAX] {
        let mut changed = declaration.clone();
        changed.expires_at = GrantTimeMs::new(expires);
        proptest::prop_assert_eq!(
            ValidatedHttpDeclaration::check(changed, &policy, &action, &[]).err(),
            Some(DeclarationRejection::Window)
        );
    }
    policy.min_epoch = RevocationEpoch::new(3);
    proptest::prop_assert_eq!(
        ValidatedHttpDeclaration::check(declaration.clone(), &policy, &action, &[]).err(),
        Some(DeclarationRejection::Epoch)
    );
    policy.min_epoch = RevocationEpoch::new(2);
    proptest::prop_assert_eq!(
        ValidatedHttpDeclaration::check(declaration.clone(), &policy, &action, &[declaration.id])
            .err(),
        Some(DeclarationRejection::Revoked)
    );
    let full = vec![GrantId::new(8); MAX_REVOKED_IDS];
    ValidatedHttpDeclaration::check(declaration.clone(), &policy, &action, &full)
        .map_err(crate::fixture_error)?;
    let mut over = full;
    over.push(GrantId::new(8));
    proptest::prop_assert_eq!(
        ValidatedHttpDeclaration::check(declaration, &policy, &action, &over).err(),
        Some(DeclarationRejection::RevocationLimit)
    );
    Ok(())
}

#[test]
fn actual_request_must_match_even_when_declaration_matches_policy()
-> proptest::test_runner::TestCaseResult {
    let (_, declaration, policy) = fixture().map_err(crate::fixture_error)?;
    for changed in [
        action("other", 1, 1024).map_err(crate::fixture_error)?,
        action("repo", 2, 1024).map_err(crate::fixture_error)?,
        action("repo", 1, 2048).map_err(crate::fixture_error)?,
    ] {
        proptest::prop_assert_ne!(
            changed.request_digest().map_err(crate::fixture_error)?,
            declaration.request
        );
        proptest::prop_assert_eq!(
            ValidatedHttpDeclaration::check(declaration.clone(), &policy, &changed, &[]).err(),
            Some(DeclarationRejection::Request)
        );
    }
    Ok(())
}

#[test]
fn decode_and_header_deadline_limits_are_inherited_from_request_digest()
-> proptest::test_runner::TestCaseResult {
    let (_, declaration, policy) = fixture().map_err(crate::fixture_error)?;
    let repository = RepositoryRef::new("owner", "repo").map_err(crate::fixture_error)?;
    let peer = SocketAddr::from(([1, 1, 1, 1], 443));
    let changed_decode = WorkflowCountAction::new(
        &repository,
        peer,
        HttpLimits::new(1024, 1024, Duration::from_secs(1)).map_err(crate::fixture_error)?,
        DecodeLimits::new(1024, 8, 64, 128).map_err(crate::fixture_error)?,
    )
    .map_err(crate::fixture_error)?;
    let changed_headers = WorkflowCountAction::new(
        &repository,
        peer,
        HttpLimits::new(1024, 2048, Duration::from_secs(1)).map_err(crate::fixture_error)?,
        DecodeLimits::new(1024, 8, 128, 128).map_err(crate::fixture_error)?,
    )
    .map_err(crate::fixture_error)?;
    let changed_deadline = WorkflowCountAction::new(
        &repository,
        peer,
        HttpLimits::new(1024, 1024, Duration::from_secs(2)).map_err(crate::fixture_error)?,
        DecodeLimits::new(1024, 8, 128, 128).map_err(crate::fixture_error)?,
    )
    .map_err(crate::fixture_error)?;
    for changed in [changed_decode, changed_headers, changed_deadline] {
        proptest::prop_assert_ne!(
            changed.request_digest().map_err(crate::fixture_error)?,
            declaration.request
        );
        proptest::prop_assert_eq!(
            ValidatedHttpDeclaration::check(declaration.clone(), &policy, &changed, &[]).err(),
            Some(DeclarationRejection::Request)
        );
    }
    Ok(())
}

#[test]
fn check_identity_rejects_each_invalid_principal_before_invocation_check()
-> proptest::test_runner::TestCaseResult {
    let (_action, base_decl, base_policy) = fixture().map_err(crate::fixture_error)?;
    let invalid: ApproverId =
        postcard::from_bytes(&postcard::to_allocvec("").map_err(crate::fixture_error)?)
            .map_err(crate::fixture_error)?;
    proptest::prop_assert!(!invalid.is_valid());

    let mut d1 = base_decl.clone();
    let mut p1 = base_policy.clone();
    d1.subject = invalid.clone();
    p1.artifact = WorkflowDigest::from_bytes([9; 32]);
    proptest::prop_assert_eq!(
        check_identity(&d1, &p1),
        Err(DeclarationRejection::Identity)
    );

    let mut p2 = base_policy.clone();
    p2.expected_issuer = invalid.clone();
    p2.artifact = WorkflowDigest::from_bytes([9; 32]);
    proptest::prop_assert_eq!(
        check_identity(&base_decl, &p2),
        Err(DeclarationRejection::Identity)
    );

    let mut p3 = base_policy.clone();
    p3.expected_subject = invalid;
    p3.artifact = WorkflowDigest::from_bytes([9; 32]);
    proptest::prop_assert_eq!(
        check_identity(&base_decl, &p3),
        Err(DeclarationRejection::Identity)
    );

    Ok(())
}
