use super::*;
use crate::fixture_error;
use crate::{HttpLimits, get_once};
use proptest::{prop_assert, prop_assert_eq, test_runner::TestCaseResult};
use std::sync::mpsc;

// Exercise real unwinding without letting an unrelated assertion satisfy a panic check.
#[derive(Debug)]
struct CustodyUnwind;

const RESPONSE: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 17\r\nConnection: close\r\n\r\n{\"total_count\":3}";

fn raw(endpoint: &PinnedGet, bytes: &[u8]) -> Result<Vec<u8>, FixtureError> {
    let mut stream = TcpStream::connect_timeout(&endpoint.address, IO_BUDGET)?;
    stream.set_read_timeout(Some(IO_BUDGET))?;
    stream.set_write_timeout(Some(IO_BUDGET))?;
    stream.write_all(bytes)?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut response = Vec::new();
    stream
        .take(u64::try_from(RESPONSE_BYTES + 1).map_err(|_| FixtureError::Bounds)?)
        .read_to_end(&mut response)?;
    Ok(response)
}

#[test]
fn bounded_response_runs_real_transport_and_reaps_worker() -> TestCaseResult {
    let limits = HttpLimits::new(1024, 1024, Duration::from_millis(500)).map_err(fixture_error)?;
    let (response, capture) =
        with_response(RESPONSE, |endpoint| get_once(&endpoint, limits)).map_err(fixture_error)?;
    let observed = response.map_err(fixture_error)?;
    prop_assert_eq!(observed.status(), 200);
    prop_assert_eq!(observed.body(), b"{\"total_count\":3}");
    prop_assert!(capture.request.starts_with(b"GET /observed HTTP/1.1\r\n"));
    prop_assert!(capture.request.ends_with(b"\r\n\r\n"));
    prop_assert!(capture.request.len() <= REQUEST_BYTES);
    Ok(())
}

#[test]
fn oversized_response_rejects_before_operation_or_spawn() {
    static TOO_LARGE: [u8; RESPONSE_BYTES + 1] = [0; RESPONSE_BYTES + 1];
    let mut called = false;
    let result = with_response(&TOO_LARGE, |_| {
        called = true;
    });
    assert!(matches!(
        result,
        Err(FixtureFailure::Closed(FixtureError::Bounds))
    ));
    assert!(!called);
}

#[test]
fn pending_status_and_test_panic_preserve_static_custody_until_reap() -> TestCaseResult {
    with_custody(|owner| {
        if owner.worker.is_some() {
            return Err(fixture_error(FixtureFailure::CleanupPending));
        }
        let (release, wait) = mpsc::channel::<()>();
        owner.worker = Some(
            thread::Builder::new()
                .spawn(move || {
                    wait.recv_timeout(Duration::from_secs(10))
                        .map_err(|_| FixtureError::Deadline)?;
                    Ok(Capture {
                        request: Vec::new(),
                        body_held: false,
                    })
                })
                .map_err(fixture_error)?,
        );
        let boundary =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> TestCaseResult {
                prop_assert!(owner.try_reap().is_none());
                prop_assert!(matches!(
                    owner.wait_reap_polls(0),
                    Err(FixtureFailure::CleanupPending)
                ));
                prop_assert!(owner.worker.is_some());
                let result = with_owned_response(owner, RESPONSE, |_| ());
                prop_assert!(matches!(result, Err(FixtureFailure::CleanupPending)));
                prop_assert!(owner.worker.is_some());
                std::panic::resume_unwind(Box::new(CustodyUnwind));
            }));
        let signalled = release.send(());
        let capture = owner.wait_reap().map_err(fixture_error)?;
        prop_assert!(owner.worker.is_none());
        prop_assert!(capture.request.is_empty());
        prop_assert!(matches!(boundary, Err(payload) if payload.is::<CustodyUnwind>()));
        prop_assert!(signalled.is_ok());
        Ok(())
    })
}

#[test]
fn worker_panic_is_reaped_and_reported() -> TestCaseResult {
    with_custody(|owner| {
        if owner.worker.is_some() {
            return Err(fixture_error(FixtureFailure::CleanupPending));
        }
        owner.worker = Some(
            thread::Builder::new()
                .spawn(|| {
                    std::panic::resume_unwind(Box::new("intentional owned-worker panic"));
                })
                .map_err(fixture_error)?,
        );
        let result = owner.wait_reap();
        prop_assert_eq!(
            result.as_ref().err(),
            Some(&FixtureFailure::Closed(FixtureError::WorkerPanic))
        );
        prop_assert!(owner.worker.is_none());
        Ok(())
    })
}

#[test]
fn operation_panic_before_connect_preserves_worker_error_precedence() {
    let result = with_response(RESPONSE, |_| {
        std::panic::resume_unwind(Box::new("before connect"))
    });
    assert!(matches!(
        result,
        Err(FixtureFailure::Closed(FixtureError::Deadline))
    ));
}

#[test]
fn operation_panic_after_response_is_reported_after_worker_reap() {
    let mut complete_response = false;
    let result = with_response(RESPONSE, |endpoint| {
        let response = raw(&endpoint, b"GET / HTTP/1.1\r\n\r\n");
        complete_response = response.as_ref().map(Vec::as_slice) == Ok(RESPONSE);
        std::panic::resume_unwind(Box::new("after complete response"));
    });
    assert!(complete_response);
    assert!(matches!(
        result,
        Err(FixtureFailure::Closed(FixtureError::OperationPanic))
    ));
}

#[test]
fn request_exact_limit_with_delimiter_and_response_exact_limit_succeed() -> TestCaseResult {
    static RESPONSE_LIMIT: [u8; RESPONSE_BYTES] = [b'x'; RESPONSE_BYTES];
    let mut request = vec![b'a'; REQUEST_BYTES - 4];
    request.extend_from_slice(b"\r\n\r\n");
    let (response, capture) = with_response(&RESPONSE_LIMIT, |endpoint| raw(&endpoint, &request))
        .map_err(fixture_error)?;
    prop_assert_eq!(response.map_err(fixture_error)?, RESPONSE_LIMIT);
    prop_assert_eq!(capture.request, request);
    Ok(())
}

#[test]
fn request_delimiter_past_limit_and_full_limit_without_delimiter_reject() {
    for suffix in [b"\r\n\r\n".as_slice(), b"".as_slice()] {
        let mut request = vec![b'a'; REQUEST_BYTES];
        request.extend_from_slice(suffix);
        let result = with_response(RESPONSE, |endpoint| raw(&endpoint, &request));
        assert!(matches!(
            result,
            Err(FixtureFailure::Closed(FixtureError::Bounds))
        ));
    }
}

#[test]
fn incomplete_client_request_has_no_successful_capture() {
    let result = with_response(RESPONSE, |endpoint| raw(&endpoint, b"GET /"));
    assert!(matches!(
        result,
        Err(FixtureFailure::Closed(FixtureError::IncompleteRequest))
    ));
}

#[test]
fn queued_extra_connection_rejects_success() {
    let result = with_response(RESPONSE, |endpoint| -> Result<(), FixtureError> {
        let response = raw(&endpoint, b"GET / HTTP/1.1\r\n\r\n")?;
        assert_eq!(response, RESPONSE);
        let extra = TcpStream::connect_timeout(&endpoint.address, IO_BUDGET)?;
        drop(extra);
        Ok(())
    });
    assert!(matches!(
        result,
        Err(FixtureFailure::Closed(FixtureError::ExtraConnection))
    ));
}

#[test]
fn actual_mutex_poison_recovers_existing_worker_without_detach() -> TestCaseResult {
    with_serialized(|| {
        let (release, wait) = mpsc::channel::<()>();
        let boundary = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            with_custody_lock(&CUSTODY, |owner| -> Result<(), FixtureFailure> {
                if owner.worker.is_some() {
                    return Err(FixtureFailure::CleanupPending);
                }
                owner.worker = Some(
                    thread::Builder::new()
                        .spawn(move || {
                            wait.recv_timeout(Duration::from_secs(10))
                                .map_err(|_| FixtureError::Deadline)?;
                            Ok(Capture {
                                request: Vec::new(),
                                body_held: false,
                            })
                        })
                        .map_err(FixtureError::from)?,
                );
                std::panic::resume_unwind(Box::new(CustodyUnwind));
            })
        }));
        let poisoned = CUSTODY.is_poisoned();
        let signalled = release.send(());
        with_custody_lock(&CUSTODY, |owner| {
            let retained = owner.worker.is_some();
            let capture = owner.wait_reap().map_err(fixture_error)?;
            prop_assert!(matches!(boundary, Err(payload) if payload.is::<CustodyUnwind>()));
            prop_assert!(poisoned);
            prop_assert!(retained);
            prop_assert!(signalled.is_ok());
            prop_assert!(capture.request.is_empty());
            prop_assert!(owner.worker.is_none());
            Ok(())
        })
    })
}

#[test]
fn held_body_cleanup_pending_keeps_worker_until_explicit_reap() -> TestCaseResult {
    with_custody(|owner| {
        let limits =
            HttpLimits::new(1024, 1024, Duration::from_millis(500)).map_err(fixture_error)?;
        let mut saw_timeout_after_headers = false;
        let result = with_owned_behavior_reap_limit(
            owner,
            TIMED_HEADERS,
            BodyTiming::HoldUntilOperationReturns,
            0,
            |endpoint| {
                let (observed, parsed) =
                    crate::transport::local_observed_get_once(&endpoint, limits);
                saw_timeout_after_headers =
                    parsed && matches!(observed, Err(crate::AttemptFailure::Timeout));
            },
        );
        let pending_status = matches!(result, Err(FixtureFailure::CleanupPending));
        let retained = owner.worker.is_some();
        let capture = owner.wait_reap().map_err(fixture_error)?;
        prop_assert!(saw_timeout_after_headers);
        prop_assert!(pending_status);
        prop_assert!(retained);
        prop_assert!(capture.body_held);
        prop_assert!(owner.worker.is_none());
        Ok(())
    })
}

fn completed_local_cleanup(
    operation: impl FnOnce() -> Result<Capture, FixtureError> + Send + 'static,
) -> Result<(LocalCleanupState, bool, bool, bool), FixtureError> {
    with_serialized(|| {
        let worker = thread::Builder::new()
            .spawn(operation)
            .map_err(FixtureError::from)?;
        let mut owner = CustodyOwner {
            worker: Some(worker),
        };
        let mut finished = false;
        for _ in 0..POLLS {
            if owner.worker.as_ref().is_some_and(JoinHandle::is_finished) {
                finished = true;
                break;
            }
            thread::sleep(POLL_DELAY);
        }
        let state = cleanup_state(&mut owner);
        let retained = owner.worker.is_some();
        let joined = owner
            .worker
            .take()
            .is_none_or(|worker| worker.join().is_ok());
        Ok((state, finished, retained, joined))
    })
}

#[test]
fn cleanup_state_reports_no_worker_for_isolated_empty_custody() {
    let mut owner = CustodyOwner { worker: None };
    assert_eq!(cleanup_state(&mut owner), LocalCleanupState::NoWorker);
    assert!(owner.worker.is_none());
}

#[test]
fn cleanup_state_pending_retains_real_local_worker_until_explicit_join() -> TestCaseResult {
    with_serialized(|| {
        let (release, wait) = mpsc::channel::<()>();
        let worker = thread::Builder::new()
            .spawn(move || {
                wait.recv_timeout(Duration::from_secs(10))
                    .map_err(|_| FixtureError::Deadline)?;
                Ok(Capture {
                    request: Vec::new(),
                    body_held: false,
                })
            })
            .map_err(fixture_error)?;
        let mut owner = CustodyOwner {
            worker: Some(worker),
        };
        let state = cleanup_state(&mut owner);
        let retained = owner.worker.is_some();
        let signalled = release.send(());
        let reaped = owner.worker.take().map(JoinHandle::join);
        prop_assert_eq!(state, LocalCleanupState::Pending);
        prop_assert!(retained);
        prop_assert!(signalled.is_ok());
        prop_assert!(matches!(reaped, Some(Ok(Ok(_)))));
        prop_assert_eq!(cleanup_state(&mut owner), LocalCleanupState::NoWorker);
        Ok(())
    })
}

#[test]
fn cleanup_state_reaps_successful_real_local_worker() -> TestCaseResult {
    let (state, finished, retained, joined) = completed_local_cleanup(|| {
        Ok(Capture {
            request: Vec::new(),
            body_held: false,
        })
    })
    .map_err(fixture_error)?;
    prop_assert!(finished);
    prop_assert_eq!(state, LocalCleanupState::Reaped);
    prop_assert!(!retained);
    prop_assert!(joined);
    Ok(())
}

#[test]
fn cleanup_state_reaps_failed_real_local_worker() -> TestCaseResult {
    let (state, finished, retained, joined) =
        completed_local_cleanup(|| Err(FixtureError::Deadline)).map_err(fixture_error)?;
    prop_assert!(finished);
    prop_assert_eq!(state, LocalCleanupState::ReapedWithFailure);
    prop_assert!(!retained);
    prop_assert!(joined);
    Ok(())
}

#[test]
fn cleanup_state_reaps_panicked_real_local_worker() -> TestCaseResult {
    let (state, finished, retained, joined) = completed_local_cleanup(|| {
        std::panic::resume_unwind(Box::new("intentional isolated cleanup-state worker panic"));
    })
    .map_err(fixture_error)?;
    prop_assert!(finished);
    prop_assert_eq!(state, LocalCleanupState::ReapedWithFailure);
    prop_assert!(!retained);
    prop_assert!(joined);
    Ok(())
}

#[test]
fn public_cleanup_poll_observes_empty_state_without_recursive_serial_lock() {
    assert_eq!(
        crate::poll_local_conformance_cleanup(),
        LocalCleanupState::NoWorker
    );
}
