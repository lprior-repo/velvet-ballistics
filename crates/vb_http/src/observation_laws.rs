use super::{HeaderMap, append, observed};
use crate::authorization_policy::{
    DeclarationRejection, HttpDeclarationV1, HttpRequestPolicy, ValidatedHttpDeclaration,
};
use crate::hurl::{
    HurlEvalError, ResponseHeader, evaluate_hurl, evaluate_hurl_with_header_predicates,
    evaluate_hurl_with_headers, parse_hurl, parse_hurl_with_header_predicates,
    parse_hurl_with_headers,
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
/// Canonical sensitive response headers stripped by `vb_http::observation`.
const SENSITIVE_RESPONSE_HEADERS: [&str; 9] = [
    "set-cookie",
    "set-cookie2",
    "cookie",
    "www-authenticate",
    "proxy-authenticate",
    "authorization",
    "proxy-authorization",
    "authentication-info",
    "proxy-authentication-info",
];

/// Extended sensitive header names (including API-key style headers) used to
/// verify whitespace-smuggling rejection in `vb_http::hurl`.
const WHITESPACE_SMUGGLE_TARGETS: [&str; 10] = [
    "Authorization",
    "Proxy-Authorization",
    "Set-Cookie",
    "Set-Cookie2",
    "Cookie",
    "WWW-Authenticate",
    "Proxy-Authenticate",
    "Authentication-Info",
    "Proxy-Authentication-Info",
    "X-Api-Key",
];

const BENIGN_RESPONSE_HEADERS: [&str; 6] = [
    "content-type",
    "cache-control",
    "etag",
    "x-request-id",
    "x-ratelimit-remaining",
    "x-safe-observer",
];

fn is_vb_http_sensitive_header(name: &str) -> bool {
    SENSITIVE_RESPONSE_HEADERS
        .iter()
        .any(|sensitive| name.eq_ignore_ascii_case(sensitive))
}

fn apply_ascii_case_mask(input: &str, mask: u64) -> String {
    let mut out = String::with_capacity(input.len());
    for (idx, ch) in input.chars().enumerate() {
        let shift = u32::try_from(idx & 63).unwrap_or(0);
        let bit = mask.checked_shr(shift).map_or(0, |shifted| shifted & 1);
        if bit == 1 {
            out.push(ch.to_ascii_uppercase());
        } else {
            out.push(ch.to_ascii_lowercase());
        }
    }
    out
}

fn arb_sensitive_header_name() -> impl Strategy<Value = String> {
    (0_usize..SENSITIVE_RESPONSE_HEADERS.len(), any::<u64>()).prop_map(|(idx, mask)| {
        let base = SENSITIVE_RESPONSE_HEADERS
            .get(idx)
            .copied()
            .unwrap_or("authorization");
        apply_ascii_case_mask(base, mask)
    })
}

fn arb_benign_header_name() -> impl Strategy<Value = String> {
    (0_usize..BENIGN_RESPONSE_HEADERS.len(), any::<u64>()).prop_map(|(idx, mask)| {
        let base = BENIGN_RESPONSE_HEADERS
            .get(idx)
            .copied()
            .unwrap_or("x-safe-observer");
        apply_ascii_case_mask(base, mask)
    })
}

fn arb_whitespace_padding() -> impl Strategy<Value = &'static str> {
    prop_oneof![
        Just(" "),
        Just("\t"),
        Just("  "),
        Just("\r"),
        Just("\n"),
        Just("\r\n"),
        Just(" \t "),
    ]
}

fn arb_safe_header_value() -> impl Strategy<Value = String> {
    "[A-Za-z0-9._:/;=, -]{1,32}"
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn http_sensitive_headers_are_stripped_while_benign_headers_survive_hurl_evaluation(
        sensitive_entries in prop::collection::vec(
            (arb_sensitive_header_name(), arb_safe_header_value()),
            1..=12,
        ),
        benign_entries in prop::collection::vec(
            (arb_benign_header_name(), arb_safe_header_value()),
            1..=8,
        ),
        query_case_mask in any::<u64>(),
    ) {
        let mut headers = HeaderMap::new();
        for idx in 0..sensitive_entries.len().max(benign_entries.len()) {
            for (name, value) in sensitive_entries.get(idx).into_iter().chain(benign_entries.get(idx)) {
                append(&mut headers, name, value.as_bytes())
                    .map_err(|err| TestCaseError::fail(err.to_string()))?;
            }
        }
        let response = observed(&headers).map_err(|err| TestCaseError::fail(err.to_string()))?;
        let redacted: Vec<_> = response.headers()
            .map(|field| ResponseHeader { name: field.name, value: field.value })
            .collect();
        prop_assert_eq!(redacted.len(), benign_entries.len());
        for field in &redacted {
            prop_assert!(
                !is_vb_http_sensitive_header(field.name),
                "sensitive header `{}` leaked past redaction",
                field.name
            );
        }

        // Invariant 2: querying any sensitive header via vb_http::hurl fails `exists`.
        for (sensitive_name, _) in &sensitive_entries {
            let query_name = apply_ascii_case_mask(sensitive_name, query_case_mask);
            let script = format!("GET /observed\nHTTP 200\n[Asserts]\nheader \"{query_name}\" exists\n");
            let plan = match parse_hurl_with_headers(&script) {
                Ok(plan) => plan,
                Err(err) => {
                    prop_assert!(false, "valid sensitive header query failed to parse: {err}");
                    return Ok(());
                }
            };
            let eval = evaluate_hurl_with_headers(&plan, 200, &redacted, b"{}");
            prop_assert_eq!(
                eval,
                Err(HurlEvalError::AssertionFailed { index: 1 }),
                "sensitive header `{}` must not be observable after redaction",
                query_name
            );
        }

        // Invariant 3: every benign header remains observable under arbitrary ASCII casing.
        for (benign_name, _) in &benign_entries {
            let query_name = apply_ascii_case_mask(benign_name, query_case_mask);
            let script = format!("GET /observed\nHTTP 200\n[Asserts]\nheader \"{query_name}\" exists\n");
            let plan = match parse_hurl_with_headers(&script) {
                Ok(plan) => plan,
                Err(err) => {
                    prop_assert!(false, "valid benign header query failed to parse: {err}");
                    return Ok(());
                }
            };
            let eval = evaluate_hurl_with_headers(&plan, 200, &redacted, b"{}");
            prop_assert_eq!(
                eval,
                Ok(()),
                "benign header `{}` should remain observable",
                query_name
            );
        }
    }

    #[test]
    fn http_whitespace_smuggled_sensitive_header_names_are_always_rejected(
        target_idx in 0_usize..WHITESPACE_SMUGGLE_TARGETS.len(),
        case_mask in any::<u64>(),
        pad in arb_whitespace_padding(),
        position in 0_u8..3_u8,
        value in arb_safe_header_value(),
    ) {
        let base = WHITESPACE_SMUGGLE_TARGETS
            .get(target_idx)
            .copied()
            .unwrap_or("Authorization");
        let cased = apply_ascii_case_mask(base, case_mask);
        let smuggled = match position {
            0 => format!("{pad}{cased}"),
            1 => format!("{cased}{pad}"),
            _ => format!("{pad}{cased}{pad}"),
        };

        let plan = match parse_hurl_with_headers("GET /observed\nHTTP 200\n[Asserts]\nstatus == 200\n") {
            Ok(plan) => plan,
            Err(err) => {
                prop_assert!(false, "baseline plan failed to parse: {err}");
                return Ok(());
            }
        };

        let headers = [
            ResponseHeader {
                name: "x-safe",
                value: "ok",
            },
            ResponseHeader {
                name: smuggled.as_str(),
                value: value.as_str(),
            },
        ];

        let eval = evaluate_hurl_with_headers(&plan, 200, &headers, b"{}");
        prop_assert_eq!(
            eval,
            Err(HurlEvalError::InvalidHeader),
            "whitespace-smuggled header `{:?}` must be rejected",
            smuggled
        );
    }

    #[test]
    fn http_hurl_rejects_control_or_non_ascii_header_values_and_over_limit_counts(
        bad_byte in prop_oneof![
            0_u8..=8_u8,
            10_u8..=31_u8,
            Just(127_u8),
        ],
        prefix in "[A-Za-z0-9]{0,8}",
        suffix in "[A-Za-z0-9]{0,8}",
        extra_headers in 65_usize..=80_usize,
    ) {
        let plan = match parse_hurl_with_headers("GET /observed\nHTTP 200\n[Asserts]\nstatus == 200\n") {
            Ok(plan) => plan,
            Err(err) => {
                prop_assert!(false, "baseline plan failed to parse: {err}");
                return Ok(());
            }
        };

        // Disallowed control character inside header value must be rejected.
        let mut bad_value = prefix;
        bad_value.push(char::from(bad_byte));
        bad_value.push_str(&suffix);
        let bad_headers = [ResponseHeader {
            name: "x-safe",
            value: bad_value.as_str(),
        }];
        prop_assert_eq!(
            evaluate_hurl_with_headers(&plan, 200, &bad_headers, b"{}"),
            Err(HurlEvalError::InvalidHeader)
        );

        // More than 64 headers must be rejected with HeaderBound.
        let many_headers: Vec<ResponseHeader<'static>> = (0..extra_headers)
            .map(|_| ResponseHeader {
                name: "x-safe",
                value: "a",
            })
            .collect();
        prop_assert_eq!(
            evaluate_hurl_with_headers(&plan, 200, &many_headers, b"{}"),
            Err(HurlEvalError::HeaderBound)
        );
    }

    #[test]
    fn http_hurl_parsers_and_evaluators_are_total_on_arbitrary_input(
        source in any::<String>(),
        status in 0_u16..=999_u16,
        body in prop::collection::vec(any::<u8>(), 0..=128),
    ) {
        if let Ok(plan) = parse_hurl(&source) {
            let _res = evaluate_hurl(&plan, status, &body);
        }
        if let Ok(plan) = parse_hurl_with_headers(&source) {
            let _res = evaluate_hurl_with_headers(&plan, status, &[], &body);
        }
        if let Ok(plan) = parse_hurl_with_header_predicates(&source) {
            let _res = evaluate_hurl_with_header_predicates(&plan, status, &[], &body);
        }
    }
}

// ---------------------------------------------------------------------------
// 2. vb_http SSRF pinning, RepositoryRef, JSON decoder & authorization policy
// ---------------------------------------------------------------------------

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

        // Non-public IPv4 must be rejected as Peer.
        let v4_res = PinnedGet::https(
            valid_uri,
            SocketAddr::new(IpAddr::V4(non_public_v4), 443),
            JsonMediaType::GitHub,
        );
        prop_assert_eq!(v4_res.err(), Some(RequestRejection::Peer));

        // Any IPv6 address must be rejected as Peer.
        let v6_res = PinnedGet::https(
            valid_uri,
            SocketAddr::new(IpAddr::V6(v6), 443),
            JsonMediaType::GitHub,
        );
        prop_assert_eq!(v6_res.err(), Some(RequestRejection::Peer));

        // Any port other than 443 must be rejected as Peer.
        let port_res = PinnedGet::https(
            valid_uri,
            SocketAddr::new(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), bad_port),
            JsonMediaType::GitHub,
        );
        prop_assert_eq!(port_res.err(), Some(RequestRejection::Peer));

        // Non-HTTPS scheme must be rejected as Endpoint.
        let http_res = PinnedGet::https(
            "http://api.github.com/repos/owner/repo",
            public_peer,
            JsonMediaType::GitHub,
        );
        prop_assert_eq!(http_res.err(), Some(RequestRejection::Endpoint));

        // Non-api.github.com host must be rejected as Endpoint.
        let host_uri = format!("https://{bad_host}/repos/owner/repo");
        let host_res = PinnedGet::https(&host_uri, public_peer, JsonMediaType::GitHub);
        prop_assert_eq!(host_res.err(), Some(RequestRejection::Endpoint));

        // Fragment in URI must be rejected as Endpoint.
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

        // Arbitrary bytes must never panic.
        let _arbitrary = decode_workflow_count_body(&raw_bytes, limits);

        // Valid nonnegative integer round-trips exactly.
        let valid_json = format!("{{\"total_count\":{nonneg},\"workflows\":[]}}");
        let decoded = decode_workflow_count_body(valid_json.as_bytes(), limits);
        match decoded {
            Ok(count) => prop_assert_eq!(count.get(), nonneg),
            Err(err) => {
                prop_assert!(false, "valid workflow count JSON failed: {err:?}");
                return Ok(());
            }
        }

        // Negative integer is always rejected with WorkflowCountOutOfRange.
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

        // Baseline valid declaration succeeds.
        prop_assert!(
            ValidatedHttpDeclaration::check(base_decl.clone(), &base_policy, &action, &[]).is_ok()
        );

        // Wrong version -> Version.
        let mut wrong_ver = base_decl.clone();
        wrong_ver.version = bad_version;
        prop_assert_eq!(
            ValidatedHttpDeclaration::check(wrong_ver, &base_policy, &action, &[]).err(),
            Some(DeclarationRejection::Version)
        );

        // Expired (`now == expires_at`) -> Time.
        let mut expired_policy = base_policy.clone();
        expired_policy.now = GrantTimeMs::new(expires_at);
        prop_assert_eq!(
            ValidatedHttpDeclaration::check(base_decl.clone(), &expired_policy, &action, &[]).err(),
            Some(DeclarationRejection::Time)
        );

        // Stale revocation epoch -> Epoch.
        let mut stale_decl = base_decl.clone();
        stale_decl.revocation_epoch = RevocationEpoch::new(min_epoch_raw.saturating_sub(1));
        prop_assert_eq!(
            ValidatedHttpDeclaration::check(stale_decl, &base_policy, &action, &[]).err(),
            Some(DeclarationRejection::Epoch)
        );

        // Revoked grant ID -> Revoked.
        let revoked = [base_decl.id];
        prop_assert_eq!(
            ValidatedHttpDeclaration::check(base_decl, &base_policy, &action, &revoked).err(),
            Some(DeclarationRejection::Revoked)
        );
    }
}
