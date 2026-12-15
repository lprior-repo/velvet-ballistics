use super::*;
use crate::hurl::{parse_hurl, parse_hurl_with_headers};
use crate::test_support::with_response;
use std::time::Duration;

#[test]
fn status_bridge_evaluates_the_real_exchange_and_retains_opaque_body()
-> proptest::test_runner::TestCaseResult {
    for (source, status, expected) in [
        (
            "GET /observed\nHTTP 200\n[Asserts]\nstatus >= 200\nstatus < 300",
            200,
            None,
        ),
        (
            "GET /observed\nHTTP 200",
            201,
            Some(HurlEvalError::RequiredStatus {
                expected: 200,
                actual: 201,
            }),
        ),
        (
            "GET /observed\nHTTP 200\n[Asserts]\nstatus == 201",
            200,
            Some(HurlEvalError::AssertionFailed { index: 1 }),
        ),
    ] {
        let plan = parse_hurl(source).map_err(crate::fixture_error)?;
        let mut wire =
            format!("HTTP/1.1 {status} Status\r\nContent-Length: 2\r\n\r\n").into_bytes();
        wire.extend_from_slice(&[0xff, 0]);
        let limits =
            HttpLimits::new(2, 4096, Duration::from_secs(1)).map_err(crate::fixture_error)?;
        let (result, capture) = with_response(wire, false, |endpoint| {
            execute_hurl(&plan, &endpoint, limits)
        })
        .map_err(crate::fixture_error)?;
        match expected {
            Some(error) => proptest::prop_assert!(
                matches!(result, Err(HurlAttemptFailure::Evaluation(actual)) if actual == error)
            ),
            None => {
                let observed = result.map_err(crate::fixture_error)?;
                proptest::prop_assert_eq!(observed.status(), 200);
                proptest::prop_assert_eq!(observed.body(), &[0xff, 0]);
            }
        }
        proptest::prop_assert_eq!(capture.accepted, 1);
    }
    Ok(())
}

#[test]
fn target_and_header_profile_rejections_precede_any_connection()
-> proptest::test_runner::TestCaseResult {
    let limits = HttpLimits::new(8, 4096, Duration::from_secs(1)).map_err(crate::fixture_error)?;
    let wrong_target = parse_hurl("GET /other\nHTTP 200").map_err(crate::fixture_error)?;
    let (result, capture) = with_response(Vec::new(), true, |endpoint| {
        execute_hurl(&wrong_target, &endpoint, limits)
    })
    .map_err(crate::fixture_error)?;
    proptest::prop_assert!(matches!(result, Err(HurlAttemptFailure::Target)));
    proptest::prop_assert_eq!(capture.accepted, 0);
    proptest::prop_assert_eq!(capture.request.len(), 0);

    let headers =
        parse_hurl_with_headers("GET /observed\nHTTP 200\n[Asserts]\nheader \"x\" exists")
            .map_err(crate::fixture_error)?;
    let (result, capture) = with_response(Vec::new(), true, |endpoint| {
        execute_hurl(&headers, &endpoint, limits)
    })
    .map_err(crate::fixture_error)?;
    proptest::prop_assert!(matches!(
        result,
        Err(HurlAttemptFailure::Evaluation(
            HurlEvalError::HeaderObservationRequired
        )),
    ));
    proptest::prop_assert_eq!(capture.accepted, 0);
    proptest::prop_assert_eq!(capture.request.len(), 0);
    Ok(())
}
