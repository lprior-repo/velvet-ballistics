use super::*;
use crate::test_support::with_response;
use std::time::Duration;

#[test]
fn exchange_preserves_opaque_bytes_status_and_explicit_media_rules()
-> proptest::test_runner::TestCaseResult {
    for (status, fields, json) in [
        (201, "", false),
        (201, "Content-Type: application/json\r\n", true),
        (
            201,
            "Content-Type: APPLICATION/VND.GITHUB+JSON; charset=\"UTF-8\"\r\n",
            true,
        ),
        (201, "Content-Type: text/json\r\n", false),
        (
            201,
            "Content-Type: application/json; charset=latin1\r\n",
            false,
        ),
        (
            201,
            "Content-Type: application/json; charset=utf-8; x=y\r\n",
            false,
        ),
        (
            201,
            "Content-Type: application/json\r\nContent-Type: application/json\r\n",
            false,
        ),
        (
            302,
            "Location: /other\r\nContent-Type: application/json\r\n",
            true,
        ),
    ] {
        let mut wire =
            format!("HTTP/1.1 {status} Status\r\n{fields}Content-Length: 3\r\n\r\n",).into_bytes();
        wire.extend_from_slice(&[0xff, 0, 0x80]);
        let limits =
            HttpLimits::new(3, 4096, Duration::from_secs(1)).map_err(crate::fixture_error)?;
        let (result, capture) = with_response(wire, false, |endpoint| get_once(&endpoint, limits))
            .map_err(crate::fixture_error)?;
        let observed = result.map_err(crate::fixture_error)?;
        proptest::prop_assert_eq!(observed.status(), status);
        proptest::prop_assert_eq!(observed.body(), &[0xff, 0, 0x80]);
        proptest::prop_assert_eq!(observed.has_json_media_type(), json, "{}", fields);
        proptest::prop_assert_eq!(capture.accepted, 1);
        proptest::prop_assert_eq!(
            capture.request.lines().next(),
            Some("GET /observed HTTP/1.1")
        );
    }
    Ok(())
}

#[test]
fn body_framing_and_encoding_failures_remain_typed() -> proptest::test_runner::TestCaseResult {
    let cases: &[(&[u8], Option<AttemptFailure>)] = &[
        (b"HTTP/1.1 200 OK\r\n\r\nabcd", None),
        (b"HTTP/1.1 200 OK\r\nContent-Encoding: IDENTITY\r\n\r\nabcd", None),
        (b"HTTP/1.1 200 OK\r\n\r\nabcde", Some(AttemptFailure::BodyLimit)),
        (b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nabcde", Some(AttemptFailure::BodyLimit)),
        (b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nabc", Some(AttemptFailure::Transport)),
        (b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab", Some(AttemptFailure::Transport)),
        (b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na\r\n0\r\n\r\n", Some(AttemptFailure::Transport)),
        (b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 0\r\n\r\n", Some(AttemptFailure::Encoding)),
        (b"HTTP/1.1 200 OK\r\nContent-Encoding: identity\r\nContent-Encoding: gzip\r\n\r\n", Some(AttemptFailure::Encoding)),
        (b"HTTP/1.1 200 OK\r\nContent-Encoding: identity, identity\r\n\r\n", Some(AttemptFailure::Encoding)),
    ];
    for &(wire, expected) in cases {
        let limits =
            HttpLimits::new(4, 4096, Duration::from_secs(1)).map_err(crate::fixture_error)?;
        let (result, capture) =
            with_response(wire.to_vec(), false, |endpoint| get_once(&endpoint, limits))
                .map_err(crate::fixture_error)?;
        match expected {
            Some(error) => {
                proptest::prop_assert!(matches!(result, Err(actual) if actual == error), "{wire:?}")
            }
            None => {
                let observed = result.map_err(crate::fixture_error)?;
                proptest::prop_assert_eq!(observed.body(), b"abcd")
            }
        }
        proptest::prop_assert_eq!(capture.accepted, 1);
    }
    Ok(())
}
