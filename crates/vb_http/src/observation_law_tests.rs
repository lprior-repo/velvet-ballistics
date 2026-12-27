use crate::authorization_policy::{
    DeclarationRejection, HttpDeclarationV1, HttpRequestPolicy, ValidatedHttpDeclaration,
};
use crate::{
    DecodeError, DecodeLimits, HttpLimits, JsonMediaType, PinnedGet, RepositoryRef,
    RequestRejection, WorkflowCountAction, decode_workflow_count_body,
};
use proptest::prelude::*;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::num::NonZeroU64;
use std::time::Duration;
use vb_core::capability_grant::{GrantId, GrantTimeMs, RevocationEpoch};
use vb_core::manual_gate::ApproverId;
use vb_core::{ActionId, WorkflowDigest};
fn arb_non_public_ipv4() -> impl Strategy<Value = Ipv4Addr> {
    prop_oneof![
        (any::<u8>(), any::<u8>(), any::<u8>()).prop_map(|(b, c, d)| Ipv4Addr::new(0, b, c, d)),
        (any::<u8>(), any::<u8>(), any::<u8>()).prop_map(|(b, c, d)| Ipv4Addr::new(10, b, c, d)),
        (64_u8..=127_u8, any::<u8>(), any::<u8>())
            .prop_map(|(b, c, d)| Ipv4Addr::new(100, b, c, d)),
        (any::<u8>(), any::<u8>(), any::<u8>()).prop_map(|(b, c, d)| Ipv4Addr::new(127, b, c, d)),
        (any::<u8>(), any::<u8>()).prop_map(|(c, d)| Ipv4Addr::new(169, 254, c, d)),
        (16_u8..=31_u8, any::<u8>(), any::<u8>()).prop_map(|(b, c, d)| Ipv4Addr::new(172, b, c, d)),
        (any::<u8>(), any::<u8>()).prop_map(|(c, d)| Ipv4Addr::new(192, 0, c, d)),
        (any::<u8>(), any::<u8>()).prop_map(|(c, d)| Ipv4Addr::new(192, 168, c, d)),
        any::<u8>().prop_map(|d| Ipv4Addr::new(192, 88, 99, d)),
        (18_u8..=19_u8, any::<u8>(), any::<u8>()).prop_map(|(b, c, d)| Ipv4Addr::new(198, b, c, d)),
        any::<u8>().prop_map(|d| Ipv4Addr::new(198, 51, 100, d)),
        any::<u8>().prop_map(|d| Ipv4Addr::new(203, 0, 113, d)),
        (224_u8..=255_u8, any::<u8>(), any::<u8>(), any::<u8>())
            .prop_map(|(a, b, c, d)| Ipv4Addr::new(a, b, c, d)),
    ]
}

fn arb_ipv6() -> impl Strategy<Value = Ipv6Addr> {
    any::<[u16; 8]>().prop_map(Ipv6Addr::from)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn http_pinned_get_rejects_ssrf_peers_and_invalid_endpoints(
        non_public_v4 in arb_non_public_ipv4(),
        v6 in arb_ipv6(),
        bad_port in any::<u16>().prop_filter("port != 443", |port| *port != 443),
        bad_host in "[a-z0-9-]{1,16}\\.(example|internal|local|test)",
        fragment in "[a-z0-9]{1,16}",
    ) {
        let valid_uri = "https://api.github.com/repos/owner/repo/actions/workflows";
        let public_peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), 443);

        let v4_res = PinnedGet::https(
            valid_uri,
            SocketAddr::new(IpAddr::V4(non_public_v4), 443),
            JsonMediaType::GitHub,
        );
        prop_assert_eq!(v4_res.err(), Some(RequestRejection::Peer));

        let v6_res = PinnedGet::https(
            valid_uri,
            SocketAddr::new(IpAddr::V6(v6), 443),
            JsonMediaType::GitHub,
        );
        prop_assert_eq!(v6_res.err(), Some(RequestRejection::Peer));

        let port_res = PinnedGet::https(
            valid_uri,
            SocketAddr::new(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), bad_port),
            JsonMediaType::GitHub,
        );
        prop_assert_eq!(port_res.err(), Some(RequestRejection::Peer));

        let http_res = PinnedGet::https(
            "http://api.github.com/repos/owner/repo",
            public_peer,
            JsonMediaType::GitHub,
        );
        prop_assert_eq!(http_res.err(), Some(RequestRejection::Endpoint));

        let host_uri = format!("https://{bad_host}/repos/owner/repo");
        let host_res = PinnedGet::https(&host_uri, public_peer, JsonMediaType::GitHub);
        prop_assert_eq!(host_res.err(), Some(RequestRejection::Endpoint));

        let frag_uri = format!("{valid_uri}#{fragment}");
        let frag_res = PinnedGet::https(&frag_uri, public_peer, JsonMediaType::GitHub);
        prop_assert_eq!(frag_res.err(), Some(RequestRejection::Endpoint));
    }

    #[test]
    fn http_repository_ref_rejects_traversal_and_injection_characters(
        prefix in "[A-Za-z0-9_-]{0,8}",
        bad_char in prop_oneof![
            Just('/'),
            Just('\\'),
            Just('?'),
            Just('#'),
            Just('%'),
            Just(' '),
            Just('\t'),
            Just('\r'),
            Just('\n'),
            Just('\0'),
            Just(':'),
            Just('@'),
        ],
        suffix in "[A-Za-z0-9_-]{0,8}",
        valid_owner in "[A-Za-z0-9_-]{1,32}",
        valid_repo in "[A-Za-z0-9_-]{1,32}",
    ) {
        let tainted = format!("{prefix}{bad_char}{suffix}");
        prop_assert_eq!(
            RepositoryRef::new(&tainted, &valid_repo),
            Err(RequestRejection::Endpoint)
        );
        prop_assert_eq!(
            RepositoryRef::new(&valid_owner, &tainted),
            Err(RequestRejection::Endpoint)
        );
        prop_assert_eq!(
            RepositoryRef::new(".", &valid_repo),
            Err(RequestRejection::Endpoint)
        );
        prop_assert_eq!(
            RepositoryRef::new("..", &valid_repo),
            Err(RequestRejection::Endpoint)
        );
        prop_assert!(RepositoryRef::new(&valid_owner, &valid_repo).is_ok());
    }

    #[test]
    fn http_json_workflow_count_decoder_totality_and_sign_bounds(
        raw_bytes in prop::collection::vec(any::<u8>(), 0..=256),
        nonneg in 0_i64..=1_000_000_i64,
        negative in -1_000_000_i64..=-1_i64,
    ) {
        let limits = match DecodeLimits::new(256, 8, 128, 128) {
            Ok(limits) => limits,
            Err(err) => {
                prop_assert!(false, "valid DecodeLimits rejected: {err:?}");
                return Ok(());
            }
        };

        let _arbitrary = decode_workflow_count_body(&raw_bytes, limits);

        let valid_json = format!("{{\"total_count\":{nonneg},\"workflows\":[]}}");
        let decoded = decode_workflow_count_body(valid_json.as_bytes(), limits);
        match decoded {
            Ok(count) => prop_assert_eq!(count.get(), nonneg),
            Err(err) => {
                prop_assert!(false, "valid workflow count JSON failed: {err:?}");
                return Ok(());
            }
        }

        let neg_json = format!("{{\"total_count\":{negative},\"workflows\":[]}}");
        prop_assert_eq!(
            decode_workflow_count_body(neg_json.as_bytes(), limits),
            Err(DecodeError::WorkflowCountOutOfRange)
        );
    }

    #[test]
    fn http_authorization_policy_rejects_any_tampered_field(
        bad_version in any::<u16>().prop_filter("version != 1", |v| *v != 1),
        issued_at in 1_u64..=10_000_u64,
        lifetime in 1_u64..=5_000_u64,
        grant_id_raw in 1_u64..=1_000_000_u64,
        min_epoch_raw in 1_u64..=10_000_u64,
    ) {
        let repo = match RepositoryRef::new("owner", "repo") {
            Ok(r) => r,
            Err(err) => {
                prop_assert!(false, "valid RepositoryRef failed: {err:?}");
                return Ok(());
            }
        };
        let http_limits = match HttpLimits::new(1024, 1024, Duration::from_secs(1)) {
            Ok(l) => l,
            Err(err) => {
                prop_assert!(false, "valid HttpLimits failed: {err:?}");
                return Ok(());
            }
        };
        let decode_limits = match DecodeLimits::new(1024, 8, 128, 128) {
            Ok(l) => l,
            Err(err) => {
                prop_assert!(false, "valid DecodeLimits failed: {err:?}");
                return Ok(());
            }
        };
        let action = match WorkflowCountAction::new(
            &repo,
            SocketAddr::new(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), 443),
            http_limits,
            decode_limits,
        ) {
            Ok(a) => a,
            Err(err) => {
                prop_assert!(false, "valid WorkflowCountAction failed: {err:?}");
                return Ok(());
            }
        };
        let request_digest = match action.request_digest() {
            Ok(d) => d,
            Err(err) => {
                prop_assert!(false, "request_digest failed: {err:?}");
                return Ok(());
            }
        };
        let issuer = match ApproverId::new(String::from("issuer-a")) {
            Some(id) => id,
            None => {
                prop_assert!(false, "valid issuer rejected");
                return Ok(());
            }
        };
        let subject = match ApproverId::new(String::from("subject-a")) {
            Some(id) => id,
            None => {
                prop_assert!(false, "valid subject rejected");
                return Ok(());
            }
        };
        let expires_at = issued_at.saturating_add(lifetime);
        let max_lifetime_ms = match NonZeroU64::new(lifetime) {
            Some(nz) => nz,
            None => {
                prop_assert!(false, "lifetime was zero");
                return Ok(());
            }
        };

        let base_decl = HttpDeclarationV1 {
            version: 1,
            id: GrantId::new(grant_id_raw),
            artifact: WorkflowDigest::from_bytes([1_u8; 32]),
            action: ActionId::new(7),
            request: request_digest,
            issuer,
            subject,
            issued_at: GrantTimeMs::new(issued_at),
            expires_at: GrantTimeMs::new(expires_at),
            revocation_epoch: RevocationEpoch::new(min_epoch_raw),
        };
        let base_policy = HttpRequestPolicy {
            artifact: base_decl.artifact,
            action: base_decl.action,
            request: base_decl.request,
            expected_issuer: base_decl.issuer.clone(),
            expected_subject: base_decl.subject.clone(),
            now: GrantTimeMs::new(issued_at),
            min_epoch: RevocationEpoch::new(min_epoch_raw),
            max_lifetime_ms,
        };

        prop_assert!(
            ValidatedHttpDeclaration::check(base_decl.clone(), &base_policy, &action, &[]).is_ok()
        );

        let mut wrong_ver = base_decl.clone();
        wrong_ver.version = bad_version;
        prop_assert_eq!(
            ValidatedHttpDeclaration::check(wrong_ver, &base_policy, &action, &[]).err(),
            Some(DeclarationRejection::Version)
        );

        let mut expired_policy = base_policy.clone();
        expired_policy.now = GrantTimeMs::new(expires_at);
        prop_assert_eq!(
            ValidatedHttpDeclaration::check(base_decl.clone(), &expired_policy, &action, &[]).err(),
            Some(DeclarationRejection::Time)
        );

        let mut stale_decl = base_decl.clone();
        stale_decl.revocation_epoch = RevocationEpoch::new(min_epoch_raw.saturating_sub(1));
        prop_assert_eq!(
            ValidatedHttpDeclaration::check(stale_decl, &base_policy, &action, &[]).err(),
            Some(DeclarationRejection::Epoch)
        );

        let revoked = [base_decl.id];
        prop_assert_eq!(
            ValidatedHttpDeclaration::check(base_decl, &base_policy, &action, &revoked).err(),
            Some(DeclarationRejection::Revoked)
        );
    }
}
