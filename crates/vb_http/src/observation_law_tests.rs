use crate::{
    DecodeError, DecodeLimits, JsonMediaType, PinnedGet, RepositoryRef, RequestRejection,
    decode_workflow_count_body,
};
use proptest::prelude::*;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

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
}
