use super::*;
use ureq::http::{HeaderMap, HeaderName, HeaderValue};

#[path = "observation_law_tests.rs"]
mod laws;

fn response(status: u16, body: &[u8], json_media: bool) -> HttpObservation {
    HttpObservation {
        status: ResponseStatus(status),
        body: body.to_vec(),
        json_media,
    }
}

fn append(headers: &mut HeaderMap, name: &str, value: &[u8]) -> crate::Result<()> {
    let name = HeaderName::from_bytes(name.as_bytes())?;
    let value = HeaderValue::from_bytes(value)?;
    let _same_name = headers.append(name, value);
    Ok(())
}

fn observed(headers: &HeaderMap) -> Result<HttpObservationWithHeaders, AttemptFailure> {
    Ok(HttpObservationWithHeaders::new(
        response(200, &[0xff, 0, 0x80], false),
        ObservedResponseHeaders::capture(headers)?,
    ))
}

#[test]
fn response_views_preserve_status_opaque_bytes_and_media_flag() {
    let binary = response(201, &[0xff, 0, 0x80], false);
    assert_eq!(binary.status(), 201);
    assert_eq!(binary.response_status(), ResponseStatus(201));
    assert_eq!(binary.response_status().to_string(), "201");
    assert_eq!(binary.body(), &[0xff, 0, 0x80]);
    assert!(!binary.has_json_media_type());
    assert!(response(200, b"{}", true).has_json_media_type());
}

#[test]
fn empty_capture_retains_the_response_without_fabricated_headers()
-> proptest::test_runner::TestCaseResult {
    let observation = observed(&HeaderMap::new()).map_err(crate::fixture_error)?;
    proptest::prop_assert_eq!(observation.header_count(), 0);
    proptest::prop_assert_eq!(observation.headers().len(), 0);
    proptest::prop_assert_eq!(observation.headers().next(), None);
    proptest::prop_assert_eq!(observation.response().body(), &[0xff, 0, 0x80]);
    Ok(())
}

#[test]
fn captured_fields_own_empty_duplicate_and_comma_values() -> proptest::test_runner::TestCaseResult {
    let (captured, expected) = {
        let mut headers = HeaderMap::new();
        for value in [b"a".as_slice(), b"", b"b", b"a", b"a,b"] {
            append(&mut headers, "X-CaSe", value).map_err(crate::fixture_error)?;
        }
        let expected = headers
            .iter()
            .map(|(name, value)| {
                std::str::from_utf8(value.as_bytes())
                    .map(|text| (name.as_str().to_owned(), text.to_owned()))
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(crate::fixture_error)?;
        (
            ObservedResponseHeaders::capture(&headers).map_err(crate::fixture_error)?,
            expected,
        )
    };
    let observation = HttpObservationWithHeaders::new(response(200, b"opaque", false), captured);
    proptest::prop_assert_eq!(observation.header_count(), 5);
    proptest::prop_assert_eq!(observation.headers().len(), 5);
    for _ in 0..2 {
        let fields = observation
            .headers()
            .map(|field| (field.name, field.value))
            .collect::<Vec<_>>();
        let expected_fields = expected
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect::<Vec<_>>();
        proptest::prop_assert_eq!(fields, expected_fields);
        proptest::prop_assert!(observation.headers().all(|field| field.name == "x-case"));
        let mut values = observation
            .headers()
            .map(|field| field.value)
            .collect::<Vec<_>>();
        values.sort_unstable();
        proptest::prop_assert_eq!(values, ["", "a", "a", "a,b", "b"]);
    }
    proptest::prop_assert_eq!(observation.response().body(), b"opaque");
    Ok(())
}

#[test]
fn occurrence_limit_counts_duplicate_values_at_64_and_65() -> proptest::test_runner::TestCaseResult
{
    for count in [64_usize, 65] {
        let mut headers = HeaderMap::new();
        for _ in 0..count {
            append(&mut headers, "x", b"a").map_err(crate::fixture_error)?;
        }
        let result = observed(&headers);
        if count == 64 {
            let observation = result.map_err(crate::fixture_error)?;
            proptest::prop_assert_eq!(observation.header_count(), 64);
            proptest::prop_assert!(observation.headers().all(|field| field.value == "a"));
        } else {
            proptest::prop_assert!(matches!(result, Err(AttemptFailure::HeaderLimit)));
        }
    }
    Ok(())
}

#[test]
fn single_field_budget_includes_its_name_at_65536_bytes() -> proptest::test_runner::TestCaseResult {
    for (length, accepted) in [(65_535_usize, true), (65_536, false)] {
        let mut headers = HeaderMap::new();
        append(&mut headers, "x", &vec![b'a'; length]).map_err(crate::fixture_error)?;
        let result = observed(&headers);
        if accepted {
            let observation = result.map_err(crate::fixture_error)?;
            proptest::prop_assert_eq!(observation.header_count(), 1);
            proptest::prop_assert_eq!(
                observation.headers().next().map(|field| field.value.len()),
                Some(length)
            );
        } else {
            proptest::prop_assert!(matches!(result, Err(AttemptFailure::HeaderLimit)));
        }
    }
    Ok(())
}

#[test]
fn aggregate_budget_includes_names_and_every_duplicate_value()
-> proptest::test_runner::TestCaseResult {
    for (second_length, accepted) in [(32_767_usize, true), (32_768, false)] {
        let mut headers = HeaderMap::new();
        append(&mut headers, "x", &vec![b'a'; 32_767]).map_err(crate::fixture_error)?;
        append(&mut headers, "x", &vec![b'b'; second_length]).map_err(crate::fixture_error)?;
        let result = observed(&headers);
        if accepted {
            let observation = result.map_err(crate::fixture_error)?;
            proptest::prop_assert_eq!(observation.header_count(), 2);
            proptest::prop_assert_eq!(
                observation
                    .headers()
                    .map(|field| field.value.len())
                    .sum::<usize>(),
                65_534
            );
        } else {
            proptest::prop_assert!(matches!(result, Err(AttemptFailure::HeaderLimit)));
        }
    }
    Ok(())
}

#[test]
fn supported_whitespace_is_preserved_and_invalid_text_rejects_whole_capture()
-> proptest::test_runner::TestCaseResult {
    let mut headers = HeaderMap::new();
    append(&mut headers, "x", b"\t a,b \t").map_err(crate::fixture_error)?;
    let observation = observed(&headers).map_err(crate::fixture_error)?;
    proptest::prop_assert_eq!(
        observation.headers().next().map(|field| field.value),
        Some("\t a,b \t")
    );
    append(&mut headers, "x", &[0x80]).map_err(crate::fixture_error)?;
    proptest::prop_assert!(matches!(observed(&headers), Err(AttemptFailure::Transport)));
    Ok(())
}

#[test]
fn sensitive_response_headers_are_stripped_during_capture() -> proptest::test_runner::TestCaseResult
{
    let mut headers = HeaderMap::new();
    append(&mut headers, "Set-Cookie", b"session=secret; HttpOnly")
        .map_err(crate::fixture_error)?;
    append(&mut headers, "WWW-Authenticate", b"Bearer realm=\"api\"")
        .map_err(crate::fixture_error)?;
    append(&mut headers, "Proxy-Authenticate", b"Basic realm=\"proxy\"")
        .map_err(crate::fixture_error)?;
    append(&mut headers, "Authorization", b"Bearer leaked").map_err(crate::fixture_error)?;
    append(&mut headers, "X-Safe", b"ok").map_err(crate::fixture_error)?;
    append(&mut headers, "Content-Type", b"application/json").map_err(crate::fixture_error)?;

    let observation = observed(&headers).map_err(crate::fixture_error)?;
    proptest::prop_assert_eq!(observation.header_count(), 2);
    let mut fields = observation
        .headers()
        .map(|field| (field.name, field.value))
        .collect::<Vec<_>>();
    fields.sort_unstable();
    proptest::prop_assert_eq!(
        fields,
        [("content-type", "application/json"), ("x-safe", "ok")]
    );

    let mut invalid = HeaderMap::new();
    append(&mut invalid, "Set-Cookie", &[0x80]).map_err(crate::fixture_error)?;
    proptest::prop_assert!(matches!(observed(&invalid), Err(AttemptFailure::Transport)));
    Ok(())
}

#[test]
fn workflow_projection_uses_observed_status_media_and_body_in_order()
-> proptest::test_runner::TestCaseResult {
    use crate::actions::project_workflow_count;
    use crate::{DecodeLimits, WorkflowObservationFailure};
    let limits = DecodeLimits::new(1024, 8, 128, 128).map_err(crate::fixture_error)?;
    proptest::prop_assert!(matches!(
        project_workflow_count(&response(201, b"not-json", false), limits),
        Err(WorkflowObservationFailure::Status(ResponseStatus(201)))
    ));
    proptest::prop_assert!(matches!(
        project_workflow_count(&response(200, b"not-json", false), limits),
        Err(WorkflowObservationFailure::MediaType)
    ));
    proptest::prop_assert_eq!(
        project_workflow_count(
            &response(200, br#"{"total_count":3,"workflows":[]}"#, true),
            limits,
        )
        .map_err(crate::fixture_error)?
        .get(),
        3
    );
    Ok(())
}

#[test]
fn extended_sensitive_auth_and_cookie_headers_are_stripped_and_validated()
-> proptest::test_runner::TestCaseResult {
    let mut headers = HeaderMap::new();
    append(&mut headers, "Proxy-Authorization", b"Basic c2VjcmV0").map_err(crate::fixture_error)?;
    append(&mut headers, "Cookie", b"sid=leaked").map_err(crate::fixture_error)?;
    append(&mut headers, "Set-Cookie2", b"sid=legacy; Version=1").map_err(crate::fixture_error)?;
    append(&mut headers, "Authentication-Info", b"nextnonce=\"abc\"")
        .map_err(crate::fixture_error)?;
    append(
        &mut headers,
        "Proxy-Authentication-Info",
        b"nextnonce=\"def\"",
    )
    .map_err(crate::fixture_error)?;
    append(&mut headers, "X-Retained", b"visible").map_err(crate::fixture_error)?;

    let observation = observed(&headers).map_err(crate::fixture_error)?;
    proptest::prop_assert_eq!(observation.header_count(), 1);
    proptest::prop_assert_eq!(
        observation
            .headers()
            .map(|field| (field.name, field.value))
            .collect::<Vec<_>>(),
        [("x-retained", "visible")]
    );

    let mut invalid = HeaderMap::new();
    append(&mut invalid, "Proxy-Authorization", &[0x80]).map_err(crate::fixture_error)?;
    proptest::prop_assert!(matches!(observed(&invalid), Err(AttemptFailure::Transport)));
    Ok(())
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config::with_cases(512))]

    #[test]
    fn mixed_capture_preserves_only_benign_occurrences(
        secrets in proptest::collection::vec((proptest::sample::select(vec![
            "Set-Cookie", "Set-Cookie2", "Cookie", "WWW-Authenticate", "Proxy-Authenticate",
            "Authorization", "Proxy-Authorization", "Authentication-Info", "Proxy-Authentication-Info",
        ]), "[A-Za-z0-9._:/;=, -]{1,32}"), 1..=12),
        mut benign in proptest::collection::vec((proptest::sample::select(vec![
            "content-type", "cache-control", "etag", "x-request-id", "x-ratelimit-remaining", "x-safe-observer",
        ]), "[A-Za-z0-9._:/;=, -]{1,32}"), 1..=8),
    ) {
        let mut headers = HeaderMap::new();
        for index in 0..secrets.len().max(benign.len()) {
            for (name, value) in secrets.get(index).into_iter().chain(benign.get(index)) {
                append(&mut headers, name, value.as_bytes()).map_err(crate::fixture_error)?;
            }
        }
        let capture = observed(&headers).map_err(crate::fixture_error)?;
        let mut actual = capture.headers().map(|h| (h.name, h.value.to_owned())).collect::<Vec<_>>();
        actual.sort_unstable();
        benign.sort_unstable();
        proptest::prop_assert_eq!(actual, benign);
    }
}
