use super::*;
use crate::test_support::with_response;
use std::time::Duration;

fn header_values<'a>(request: &'a str, name: &str) -> Vec<&'a str> {
    request
        .lines()
        .skip(1)
        .filter_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name).then(|| value.trim())
        })
        .collect()
}

#[test]
fn workflow_observation_sends_the_finite_wire_profile_once() -> proptest::test_runner::TestCaseResult
{
    let body = br#"{"total_count":42}"#;
    let mut wire = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len(),
    )
    .into_bytes();
    wire.extend_from_slice(body);
    let http = HttpLimits::new(128, 4096, Duration::from_secs(1)).map_err(crate::fixture_error)?;
    let decode = DecodeLimits::new(128, 4, 16, 32).map_err(crate::fixture_error)?;
    let (result, capture) = with_response(wire, false, |endpoint| {
        WorkflowCountAction::fixture(endpoint, http, decode).observe()
    })
    .map_err(crate::fixture_error)?;
    proptest::prop_assert_eq!(result.map_err(crate::fixture_error)?.get(), 42);
    proptest::prop_assert_eq!(capture.accepted, 1);
    proptest::prop_assert_eq!(
        capture.request.lines().next(),
        Some("GET /observed HTTP/1.1")
    );
    for (name, expected) in [
        ("host", "fixture.invalid"),
        ("accept", "application/vnd.github+json"),
        ("user-agent", "velvet-ballistics/0.1"),
        ("x-github-api-version", "2026-03-10"),
        ("accept-encoding", "identity"),
        ("connection", "close"),
    ] {
        proptest::prop_assert_eq!(
            header_values(&capture.request, name),
            vec![expected],
            "{}",
            name
        );
    }
    proptest::prop_assert_eq!(header_values(&capture.request, "authorization").len(), 0);
    proptest::prop_assert_eq!(header_values(&capture.request, "cookie").len(), 0);
    Ok(())
}

#[test]
fn request_digest_binds_each_finite_wire_and_projection_profile_field()
-> proptest::test_runner::TestCaseResult {
    let action = WorkflowCountAction::new(
        &RepositoryRef::new("owner", "repo").map_err(crate::fixture_error)?,
        SocketAddr::from(([1, 1, 1, 1], 443)),
        HttpLimits::new(128, 4096, Duration::from_secs(1)).map_err(crate::fixture_error)?,
        DecodeLimits::new(128, 4, 16, 32).map_err(crate::fixture_error)?,
    )
    .map_err(crate::fixture_error)?;
    let base = crate::request_profile::GITHUB;
    let digest = action.request_digest().map_err(crate::fixture_error)?;
    proptest::prop_assert_eq!(
        digest,
        action
            .digest_with_profile(base)
            .map_err(crate::fixture_error)?
    );
    for changed in [
        crate::request_profile::RequestProfile {
            accept: "application/json",
            ..base
        },
        crate::request_profile::RequestProfile {
            user_agent: "profile-test/1",
            ..base
        },
        crate::request_profile::RequestProfile {
            api_version: Some("2099-01-01"),
            ..base
        },
        crate::request_profile::RequestProfile {
            api_version: None,
            ..base
        },
        crate::request_profile::RequestProfile {
            projection_schema: "workflow-count-v2",
            ..base
        },
    ] {
        proptest::prop_assert_ne!(
            digest,
            action
                .digest_with_profile(changed)
                .map_err(crate::fixture_error)?
        );
    }
    proptest::prop_assert_eq!(
        digest,
        action.request_digest().map_err(crate::fixture_error)?
    );
    Ok(())
}
