use crate::{
    DecodeError, DecodeLimits, HttpLimits, RepositoryRef, WorkflowCount, WorkflowCountAction,
    decode_workflow_count_body,
};
use std::{net::SocketAddr, time::Duration};

fn limits() -> Result<DecodeLimits, DecodeError> {
    DecodeLimits::new(1024, 8, 128, 128)
}

#[test]
fn workflow_count_is_exact_and_accepts_zero() -> proptest::test_runner::TestCaseResult {
    for value in [0_i64, 42, 9_007_199_254_740_993, i64::MAX] {
        let body = format!("{{\"total_count\":{value},\"workflows\":[]}}");
        proptest::prop_assert_eq!(
            decode_workflow_count_body(body.as_bytes(), limits().map_err(crate::fixture_error)?)
                .map_err(crate::fixture_error)?
                .get(),
            value
        );
    }
    proptest::prop_assert_eq!(
        WorkflowCount::try_from(-1),
        Err(DecodeError::WorkflowCountOutOfRange)
    );
    Ok(())
}

#[test]
fn workflow_count_rejects_duplicates_wrong_types_and_ranges()
-> proptest::test_runner::TestCaseResult {
    proptest::prop_assert_eq!(
        decode_workflow_count_body(
            br#"{"total_count":0,"total_\u0063ount":1}"#,
            limits().map_err(crate::fixture_error)?
        ),
        Err(DecodeError::DuplicateWorkflowCount)
    );
    proptest::prop_assert_eq!(
        decode_workflow_count_body(br#"{"id":42}"#, limits().map_err(crate::fixture_error)?),
        Err(DecodeError::MissingWorkflowCount)
    );
    for token in ["-0", "-1", "9223372036854775808", "18446744073709551616"] {
        let body = format!("{{\"total_count\":{token}}}");
        proptest::prop_assert_eq!(
            decode_workflow_count_body(body.as_bytes(), limits().map_err(crate::fixture_error)?),
            Err(DecodeError::WorkflowCountOutOfRange)
        );
    }
    for token in ["null", "true", "1.0", "1e0", "\"1\""] {
        let body = format!("{{\"total_count\":{token}}}");
        proptest::prop_assert_eq!(
            decode_workflow_count_body(body.as_bytes(), limits().map_err(crate::fixture_error)?),
            Err(DecodeError::InvalidWorkflowCount)
        );
    }
    Ok(())
}

#[test]
fn workflow_count_requires_complete_bounded_body() -> proptest::test_runner::TestCaseResult {
    for body in [
        br#"{"total_count":42}{}"#.as_slice(),
        br#"{"total_count":42,"workflows":["#,
    ] {
        proptest::prop_assert_eq!(
            decode_workflow_count_body(body, limits().map_err(crate::fixture_error)?),
            Err(DecodeError::InvalidJson)
        );
    }
    proptest::prop_assert_eq!(
        decode_workflow_count_body(
            br#"{"total_count":42}"#,
            DecodeLimits::new(32, 2, 2, 16).map_err(crate::fixture_error)?
        ),
        Err(DecodeError::NodeLimit)
    );
    Ok(())
}

#[test]
fn workflow_count_digest_binds_destination_and_each_resource_limit()
-> proptest::test_runner::TestCaseResult {
    let digest = |repository: &RepositoryRef, peer, http, decode| {
        WorkflowCountAction::new(repository, peer, http, decode)?.request_digest()
    };
    let repository = RepositoryRef::new("owner", "repo").map_err(crate::fixture_error)?;
    let peer = SocketAddr::from(([1, 1, 1, 1], 443));
    let http = HttpLimits::new(1024, 2048, Duration::from_secs(1)).map_err(crate::fixture_error)?;
    let decode = DecodeLimits::new(1024, 8, 128, 128).map_err(crate::fixture_error)?;
    let original = digest(&repository, peer, http, decode).map_err(crate::fixture_error)?;
    proptest::prop_assert_eq!(
        original,
        digest(&repository, peer, http, decode).map_err(crate::fixture_error)?
    );
    for (field, changed) in [
        (
            "owner",
            RepositoryRef::new("other-owner", "repo").map_err(crate::fixture_error)?,
        ),
        (
            "repository",
            RepositoryRef::new("owner", "other-repo").map_err(crate::fixture_error)?,
        ),
    ] {
        proptest::prop_assert_ne!(
            original,
            digest(&changed, peer, http, decode).map_err(crate::fixture_error)?,
            "{}",
            field
        );
    }
    proptest::prop_assert_ne!(
        original,
        digest(
            &repository,
            SocketAddr::from(([1, 1, 1, 2], 443)),
            http,
            decode
        )
        .map_err(crate::fixture_error)?,
        "pinned peer"
    );
    for (field, changed) in [
        (
            "HTTP body bytes",
            HttpLimits::new(1025, 2048, Duration::from_secs(1)).map_err(crate::fixture_error)?,
        ),
        (
            "HTTP header bytes",
            HttpLimits::new(1024, 2049, Duration::from_secs(1)).map_err(crate::fixture_error)?,
        ),
        (
            "HTTP deadline",
            HttpLimits::new(1024, 2048, Duration::from_secs(2)).map_err(crate::fixture_error)?,
        ),
    ] {
        proptest::prop_assert_ne!(
            original,
            digest(&repository, peer, changed, decode).map_err(crate::fixture_error)?,
            "{}",
            field
        );
    }
    for (field, changed) in [
        (
            "JSON body bytes",
            DecodeLimits::new(1025, 8, 128, 128).map_err(crate::fixture_error)?,
        ),
        (
            "JSON depth",
            DecodeLimits::new(1024, 9, 128, 128).map_err(crate::fixture_error)?,
        ),
        (
            "JSON nodes",
            DecodeLimits::new(1024, 8, 129, 128).map_err(crate::fixture_error)?,
        ),
        (
            "JSON string bytes",
            DecodeLimits::new(1024, 8, 128, 129).map_err(crate::fixture_error)?,
        ),
    ] {
        proptest::prop_assert_ne!(
            original,
            digest(&repository, peer, http, changed).map_err(crate::fixture_error)?,
            "{}",
            field
        );
    }
    Ok(())
}

proptest::proptest! {
    #[test]
    fn escaped_count_wire(n in proptest::prelude::any::<u64>(), negative in proptest::prelude::any::<bool>(),
                          duplicate in proptest::prelude::any::<bool>(), short in proptest::prelude::any::<bool>()) {
        let sign = if negative { "-" } else { "" };
        let extra = if duplicate { r#", "total_count":0"# } else { "" };
        let input = format!(r#"{{"\u0074otal_count":{sign}{n}{extra}}}"#);
        let budget = input.len().saturating_sub(usize::from(short));
        let limits = crate::DecodeLimits::new(budget, 8, 32, 128)?;
        let expected = if short {
            Err(crate::DecodeError::BodyLimit)
        } else if duplicate {
            Err(crate::DecodeError::DuplicateWorkflowCount)
        } else if negative {
            Err(crate::DecodeError::WorkflowCountOutOfRange)
        } else {
            i64::try_from(n).map_err(|_| crate::DecodeError::WorkflowCountOutOfRange)
        };
        let observed = crate::decode_workflow_count_body(input.as_bytes(), limits);
        proptest::prop_assert_eq!(observed.map(crate::WorkflowCount::get), expected);
    }
}

proptest::proptest! {
    #[test]
    fn request_digest_wire(port in 1u16..=u16::MAX, body in 1usize..65536, depth in 1usize..65) {
        let address = SocketAddr::from(([127, 0, 0, 1], port));
        let action = WorkflowCountAction::fixture(
            crate::PinnedGet::fixture(address)?,
            HttpLimits::new(body, 2048, Duration::from_secs(2))?,
            DecodeLimits::new(8192, depth, 64, 512)?,
        );
        // Build the wire record independently of serde's structure/tuple traversal.
        let mut bytes = vec![1];
        for field in ["github.actions.workflow-count", "application/vnd.github+json", "velvet-ballistics/0.1"] {
            bytes.push(u8::try_from(field.len())?);
            bytes.extend(field.as_bytes());
        }
        bytes.push(1); // Some(api_version)
        let peer = format!("127.0.0.1:{port}");
        for field in ["2026-03-10", "github-workflow-count-i64-v1", "http://fixture.invalid/observed", &peer] {
            bytes.push(u8::try_from(field.len())?);
            bytes.extend(field.as_bytes());
        }
        // Media variant, HTTP sizes, seconds/nanos, and four decoder bounds.
        for n in [0, body, 2048, 2, 0, 8192, depth, 64, 512] {
            bytes.extend(postcard::to_allocvec(&n)?);
        }
        let hash = vb_core::WorkflowDigest::from_bytes(blake3::hash(&bytes).into());
        proptest::prop_assert_eq!(action.request_digest()?, vb_core::action_pack::RequestDigest::from_digest(hash));
    }
}
