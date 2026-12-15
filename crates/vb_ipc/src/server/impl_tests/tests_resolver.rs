struct CleanupPath<'a>(&'a std::path::Path);

impl Drop for CleanupPath<'_> {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_file(self.0)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            let _diagnostic = writeln!(
                std::io::stderr().lock(),
                "cleanup remove_file failed: {error}"
            );
        }
    }
}

use super::dispatch::serve_ipc_with_resolver;
use super::{WorkflowResolutionError, WorkflowResolver};
use crate::SubmitRunPayload;

#[test]
fn serve_ipc_with_none_timeout_returns_ok_when_client_connected()
-> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("serve_none_timeout");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let _client = make_client(&path)?;

    let result = serve_ipc(&mut server, &mut runtime, None);

    proptest::prop_assert_eq!(
        result,
        Ok(true),
        "serve_ipc with None timeout should succeed and return continue"
    );
    Ok(())
}

#[test]
fn serve_ipc_with_resolver_none_timeout_none_resolver_returns_ok_when_client_connected()
-> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("serve_ipc_resolver_none");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let _client = make_client(&path)?;

    let result = serve_ipc_with_resolver(&mut server, &mut runtime, None, None);

    proptest::prop_assert_eq!(
        result,
        Ok(true),
        "serve_ipc_with_resolver with None timeout and None resolver should return Ok(true)"
    );
    Ok(())
}

#[test]
fn ipc_server_error_accept_failed_display() {
    let err = IpcServerError::AcceptFailed {
        source: std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "refused"),
    };
    let msg = err.to_string();
    assert!(
        msg.contains("accept failed"),
        "expected 'accept failed' in '{msg}'"
    );
}

#[test]
fn ipc_server_error_response_encode_failed_display() {
    let err = IpcServerError::ResponseEncodeFailed;
    let msg = err.to_string();
    assert!(
        msg.contains("response encode failed"),
        "expected 'response encode failed' in '{msg}'"
    );
}

#[test]
fn ipc_server_error_incomplete_frame_display() {
    let err = IpcServerError::IncompleteFrame;
    let msg = err.to_string();
    assert!(
        msg.contains("incomplete IPC frame"),
        "expected 'incomplete IPC frame' in '{msg}'"
    );
}

struct NotFoundResolver;

impl WorkflowResolver for NotFoundResolver {
    fn resolve_workflow(
        &mut self,
        _digest: vb_core::WorkflowDigest,
    ) -> Result<vb_core::workflow::CompiledWorkflow, WorkflowResolutionError> {
        Err(WorkflowResolutionError::NotFound)
    }
}

#[test]
fn workflow_resolver_not_found_error_message() {
    let err = WorkflowResolutionError::NotFound;
    let msg = err.to_string();
    assert!(msg.contains("not found"), "expected 'not found' in '{msg}'");
}

#[test]
fn workflow_resolver_not_found_is_rejected_by_dispatch() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("resolver_not_found");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let mut client = make_client(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let submit = SubmitRunPayload {
        run_id: vb_core::RunId::new(42u64),
        workflow: vb_core::WorkflowDigest::from_bytes([0u8; 32]),
        input: vec![],
    };
    let ipc_payload = crate::IpcPayload::SubmitRun(submit);
    let payload_bytes = postcard::to_allocvec(&ipc_payload)?;
    let frame = build_frame(IpcCommand::SubmitRun, 99, &payload_bytes);
    client.write_all(&frame)?;
    client.flush()?;

    let mut resolver = NotFoundResolver;
    let result = server.poll_once_with_resolver(
        &mut runtime,
        Some(Duration::from_millis(100)),
        Some(&mut resolver),
    );
    result?;

    let response_header_bytes = read_exact_timeout(&mut client, IPC_HEADER_LEN);
    let Ok(response_header) = response_header_bytes else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "should read response header",
        ));
    };

    let payload_len = u32::from_le_bytes(
        response_header
            .get(20..24)
            .and_then(|s| <[u8; 4]>::try_from(s).ok())
            .unwrap_or([0; 4]),
    );
    let payload_len_usize = usize::try_from(payload_len)?;
    if payload_len_usize > 0 {
        let response_payload = read_exact_timeout(&mut client, payload_len_usize);
        let Ok(payload) = response_payload else {
            return Err(proptest::test_runner::TestCaseError::fail(
                "should read response payload",
            ));
        };
        let decoded: Result<IpcResponse, _> = postcard::from_bytes(&payload);
        match decoded {
            Ok(IpcResponse::PayloadError { message, .. }) => {
                proptest::prop_assert!(
                    message.contains("not found") || message.contains("digest"),
                    "expected 'not found' or 'digest' in payload error message, got '{message}'"
                );
            }
            Ok(IpcResponse::WorkflowDigestMismatch) => {}
            Ok(IpcResponse::WorkflowResolutionUnsupported) => {}
            Ok(other) => {
                proptest::prop_assert!(
                    !matches!(other, IpcResponse::Healthy),
                    "Unexpected Healthy response when resolver returned NotFound"
                );
            }
            Err(e) => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "response payload decode failed: {e}"
                )));
            }
        }
    }
    Ok(())
}
