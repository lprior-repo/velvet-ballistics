use super::*;
use crate::IpcCommand;

#[test]
fn append_read_bytes_appends_data_to_empty_buffer() {
    let mut read_buffer = Vec::new();
    let temp_buf = [0xAB_u8; 4096];
    let result = append_read_bytes(&mut read_buffer, &temp_buf, 10);
    assert_eq!(result, Ok(()), "appending 10 bytes should succeed");
    assert_eq!(read_buffer.len(), 10);
    assert_eq!(read_buffer.as_slice(), &[0xAB; 10]);
}

#[test]
fn append_read_bytes_appends_to_existing_buffer() -> proptest::test_runner::TestCaseResult {
    let mut read_buffer = vec![1, 2, 3];
    let temp_buf = [4u8; 4096];
    let result = append_read_bytes(&mut read_buffer, &temp_buf, 3);
    let Ok(()) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "appending 3 bytes should succeed",
        ));
    };
    proptest::prop_assert_eq!(read_buffer.len(), 6);
    proptest::prop_assert_eq!(read_buffer.as_slice(), &[1, 2, 3, 4, 4, 4]);
    Ok(())
}

#[test]
fn append_read_bytes_with_zero_bytes_read() -> proptest::test_runner::TestCaseResult {
    let mut read_buffer = Vec::new();
    let temp_buf = [0u8; 4096];
    let result = append_read_bytes(&mut read_buffer, &temp_buf, 0);
    let Ok(()) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "zero bytes should succeed",
        ));
    };
    proptest::prop_assert_eq!(read_buffer.len(), 0);
    Ok(())
}

#[test]
fn append_read_bytes_rejects_bytes_read_exceeding_temp_buf() -> proptest::test_runner::TestCaseResult
{
    let mut read_buffer = Vec::new();
    let temp_buf = [0u8; 4096];
    let result = append_read_bytes(&mut read_buffer, &temp_buf, 5000);
    let Err(e) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "bytes_read > temp_buf size should fail",
        ));
    };
    proptest::prop_assert!(
        matches!(e, IpcServerError::FrameInvalid { .. }),
        "expected FrameInvalid, got {e:?}"
    );
    Ok(())
}

#[test]
fn read_buffer_header_returns_incomplete_frame_for_short_buffer()
-> proptest::test_runner::TestCaseResult {
    let short_buf = vec![0u8; 10];
    let result = read_buffer_header(&short_buf);
    let Err(err) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "short buffer should fail",
        ));
    };
    let msg = err.to_string();
    proptest::prop_assert!(
        msg.contains("incomplete"),
        "expected 'incomplete' in '{msg}'"
    );
    Ok(())
}

#[test]
fn read_buffer_header_returns_incomplete_frame_for_empty_buffer()
-> proptest::test_runner::TestCaseResult {
    let empty_buf: Vec<u8> = Vec::new();
    let result = read_buffer_header(&empty_buf);
    let Err(e) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "expected IncompleteFrame for empty buffer",
        ));
    };
    proptest::prop_assert!(
        matches!(e, IpcServerError::IncompleteFrame),
        "expected IncompleteFrame, got {e:?}"
    );
    Ok(())
}

#[test]
fn read_buffer_header_succeeds_with_exact_header_length() -> proptest::test_runner::TestCaseResult {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 0);
    let encoded = header.encode();
    let Ok(encoded) = encoded else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "header should encode",
        ));
    };
    let buf = encoded.to_vec();
    let result = read_buffer_header(&buf);
    let Ok(_) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "exact header length should succeed",
        ));
    };
    Ok(())
}

#[test]
fn read_buffer_header_succeeds_with_extra_bytes() -> proptest::test_runner::TestCaseResult {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 0);
    let encoded = header.encode();
    let Ok(encoded) = encoded else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "header should encode",
        ));
    };
    let mut buf = encoded.to_vec();
    buf.extend_from_slice(&[0xFF; 100]);
    let result = read_buffer_header(&buf);
    let Ok(_) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "extra bytes after header should still succeed",
        ));
    };
    Ok(())
}

#[test]
fn frame_total_len_header_only_zero_payload() -> proptest::test_runner::TestCaseResult {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 0);
    let result = frame_total_len(&header);
    let Ok(val) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "frame_total_len should succeed",
        ));
    };
    proptest::prop_assert_eq!(val, IPC_HEADER_LEN);
    Ok(())
}

#[test]
fn frame_total_len_with_payload() -> proptest::test_runner::TestCaseResult {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 100);
    let result = frame_total_len(&header);
    let Ok(val) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "frame_total_len should succeed",
        ));
    };
    proptest::prop_assert_eq!(val, IPC_HEADER_LEN + 100);
    Ok(())
}

#[test]
fn frame_total_len_with_max_reasonable_payload() -> proptest::test_runner::TestCaseResult {
    let header = IpcFrameHeader::new(IpcCommand::SubmitRun, 0, 1, 1000);
    let result = frame_total_len(&header);
    let Ok(val) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "frame_total_len should succeed",
        ));
    };
    proptest::prop_assert_eq!(val, IPC_HEADER_LEN + 1000);
    Ok(())
}

#[test]
fn extract_payload_rejects_short_frame_boundaries_without_mutation() {
    for original in [Vec::new(), vec![0xa5; IPC_HEADER_LEN], Vec::from([0x5a])] {
        for total_len in 0..IPC_HEADER_LEN {
            let mut buffer = original.clone();
            assert!(matches!(
                crate::server::extract_payload(&mut buffer, total_len),
                Err(IpcServerError::IncompleteFrame)
            ));
            assert_eq!(buffer, original);
        }
    }
}

#[test]
fn extract_payload_returns_incomplete_when_buffer_too_short()
-> proptest::test_runner::TestCaseResult {
    let mut read_buffer = vec![0u8; 10];
    let result = extract_payload(&mut read_buffer, 50);
    let Err(e) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "expected IncompleteFrame for short buffer",
        ));
    };
    proptest::prop_assert!(
        matches!(e, IpcServerError::IncompleteFrame),
        "expected IncompleteFrame, got {e:?}"
    );
    Ok(())
}

#[test]
fn extract_payload_extracts_header_plus_payload() -> proptest::test_runner::TestCaseResult {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 4);
    let encoded = header.encode();
    let Ok(encoded) = encoded else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "header should encode",
        ));
    };
    let mut read_buffer = encoded.to_vec();
    read_buffer.extend_from_slice(b"test");
    let total_len = IPC_HEADER_LEN + 4;

    let result = extract_payload(&mut read_buffer, total_len);
    let Ok(payload) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "extract should succeed",
        ));
    };
    proptest::prop_assert_eq!(payload.as_slice(), b"test");
    Ok(())
}

#[test]
fn extract_payload_preserves_remaining_bytes_in_buffer() -> proptest::test_runner::TestCaseResult {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 4);
    let encoded = header.encode();
    let Ok(encoded) = encoded else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "header should encode",
        ));
    };
    let mut read_buffer = encoded.to_vec();
    read_buffer.extend_from_slice(b"test");
    read_buffer.extend_from_slice(b"extra");
    let total_len = IPC_HEADER_LEN + 4;

    let result = extract_payload(&mut read_buffer, total_len);
    let Ok(_) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "extract should succeed",
        ));
    };
    proptest::prop_assert_eq!(
        read_buffer.as_slice(),
        b"extra",
        "remaining bytes should stay in buffer"
    );
    Ok(())
}

#[test]
fn extract_payload_returns_empty_for_zero_payload_len() -> proptest::test_runner::TestCaseResult {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 0);
    let encoded = header.encode();
    let Ok(encoded) = encoded else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "header should encode",
        ));
    };
    let mut read_buffer = encoded.to_vec();
    let result = extract_payload(&mut read_buffer, IPC_HEADER_LEN);
    let Ok(payload) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "extract should succeed",
        ));
    };
    proptest::prop_assert_eq!(payload.len(), 0);
    Ok(())
}

#[test]
fn frame_error_response_produces_frame_error_variant() -> Result<(), String> {
    let err = IpcError::InvalidMagic { actual: 0xDEAD };
    let response = frame_error_response(err);
    let IpcResponse::FrameError { message } = response else {
        return Err("the test could not be set up".to_owned());
    };
    check_condition!(message.contains("magic"), "expected 'magic' in '{message}'");
    Ok(())
}

#[test]
fn frame_error_response_includes_display_of_source() -> Result<(), String> {
    let err = IpcError::PayloadTooLarge {
        actual: 999,
        limit: 10,
    };
    let response = frame_error_response(err);
    let IpcResponse::FrameError { message } = response else {
        return Err("the test could not be set up".to_owned());
    };
    check_condition!(
        message.contains("999"),
        "expected actual value in '{message}'"
    );
    check_condition!(
        message.contains("10"),
        "expected limit value in '{message}'"
    );
    Ok(())
}

#[test]
fn borrow_workflow_resolver_returns_none_for_none_outer() {
    let mut outer: Option<&mut dyn crate::server::WorkflowResolver> = None;
    let result = borrow_workflow_resolver(&mut outer);
    assert!(result.is_none());
}

#[test]
fn borrow_workflow_resolver_returns_some_for_some_outer() {
    struct DummyResolver;
    impl crate::server::WorkflowResolver for DummyResolver {
        fn resolve_workflow(
            &mut self,
            _digest: vb_core::WorkflowDigest,
        ) -> Result<vb_core::workflow::CompiledWorkflow, crate::server::WorkflowResolutionError>
        {
            Err(crate::server::WorkflowResolutionError::NotFound)
        }
    }
    let mut resolver = DummyResolver;
    let mut outer: Option<&mut dyn crate::server::WorkflowResolver> = Some(&mut resolver);
    let result = borrow_workflow_resolver(&mut outer);
    assert!(result.is_some());
}

#[test]
fn append_read_bytes_accepts_exactly_at_max() {
    let max = IPC_HEADER_LEN + MaxPayloadBytes::DEFAULT.get();
    let mut read_buffer = vec![0u8; max - 1];
    let temp_buf = [1u8; 4096];
    let result = append_read_bytes(&mut read_buffer, &temp_buf, 1);
    assert_eq!(result, Ok(()), "expected Ok when appending exactly to max");
    assert_eq!(read_buffer.len(), max);
}

#[test]
fn append_read_bytes_rejects_when_buffer_would_exceed_max() {
    let max = IPC_HEADER_LEN + MaxPayloadBytes::DEFAULT.get();
    let mut read_buffer = vec![0u8; max - 5];
    let temp_buf = [1u8; 4096];
    let result = append_read_bytes(&mut read_buffer, &temp_buf, 10);
    assert!(
        matches!(result, Err(IpcServerError::ReadBufferTooLarge)),
        "expected ReadBufferTooLarge when max exceeded"
    );
}

#[test]
fn append_read_bytes_rejects_at_exactly_one_over_max() {
    let max = IPC_HEADER_LEN + MaxPayloadBytes::DEFAULT.get();
    let mut read_buffer = vec![0u8; max];
    let temp_buf = [1u8; 4096];
    let result = append_read_bytes(&mut read_buffer, &temp_buf, 1);
    assert!(
        matches!(result, Err(IpcServerError::ReadBufferTooLarge)),
        "expected ReadBufferTooLarge when exactly one over max"
    );
}

#[test]
fn append_read_bytes_checked_add_overflow_returns_too_large() {
    let result = append_read_bytes_checked_add(usize::MAX, 1);
    assert!(
        matches!(result, Err(IpcServerError::ReadBufferTooLarge)),
        "expected ReadBufferTooLarge on usize overflow"
    );
}

#[test]
fn frame_total_len_checked_add_overflow_returns_too_large() {
    let result = frame_total_len_checked_add(usize::MAX, 1);
    assert!(
        matches!(result, Err(IpcServerError::ReadBufferTooLarge)),
        "expected ReadBufferTooLarge on usize overflow"
    );
}

#[test]
fn extract_payload_exact_length_clears_buffer() -> proptest::test_runner::TestCaseResult {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 4);
    let encoded = header.encode()?;
    let mut read_buffer = encoded.to_vec();
    read_buffer.extend_from_slice(b"test");
    let total_len = IPC_HEADER_LEN + 4;

    let result = extract_payload(&mut read_buffer, total_len);
    let Ok(payload) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "extract should succeed",
        ));
    };
    proptest::prop_assert_eq!(payload.as_slice(), b"test");
    proptest::prop_assert!(
        read_buffer.is_empty(),
        "read_buffer should be empty after exact extraction"
    );
    Ok(())
}

use mio::Poll;

struct ResetOnDrop;
impl Drop for ResetOnDrop {
    fn drop(&mut self) {
        test_hooks::FORCE_POSTCARD_FAIL.set(false);
        test_hooks::FORCE_HEADER_ENCODE_FAIL.set(false);
        test_hooks::FORCE_FLUSH_FAIL.set(false);
    }
}

type StreamPair = (
    mio::net::UnixStream,
    std::os::unix::net::UnixStream,
    Poll,
    mio::Token,
);
fn setup_mio_stream_with_peer() -> std::io::Result<StreamPair> {
    let (std_a, std_b) = std::os::unix::net::UnixStream::pair()?;
    std_a.set_nonblocking(true)?;
    std_b.set_nonblocking(true)?;
    let mut stream = mio::net::UnixStream::from_std(std_a);
    let poll = Poll::new()?;
    let token = mio::Token(1);
    poll.registry()
        .register(&mut stream, token, mio::Interest::READABLE)?;
    Ok((stream, std_b, poll, token))
}

#[test]
fn send_response_reregisters_when_written_zero_and_buffer_not_empty()
-> proptest::test_runner::TestCaseResult {
    let (mut stream, _peer, poll, token) = setup_mio_stream_with_peer()?;
    let registry = poll.registry().try_clone()?;

    let buf = [0u8; 4096];
    loop {
        match stream.write(&buf) {
            Ok(0) => break,
            Ok(_) => continue,
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(_) => break,
        }
    }

    let mut write_buffer = Vec::new();
    let request_header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 0);
    let response = crate::server::IpcResponse::Healthy;

    let result = send_response(
        &mut stream,
        &mut write_buffer,
        &registry,
        token,
        &request_header,
        &response,
    );

    result?;
    proptest::prop_assert!(
        !write_buffer.is_empty(),
        "write_buffer should still contain data after WouldBlock"
    );
    Ok(())
}

#[test]
fn send_response_returns_error_when_postcard_encode_fails() -> proptest::test_runner::TestCaseResult
{
    let (mut stream, _peer, poll, token) = setup_mio_stream_with_peer()?;
    let registry = poll.registry().try_clone()?;

    test_hooks::FORCE_POSTCARD_FAIL.set(true);
    let _guard = ResetOnDrop;

    let mut write_buffer = Vec::new();
    let request_header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 0);
    let response = crate::server::IpcResponse::Healthy;

    let result = send_response(
        &mut stream,
        &mut write_buffer,
        &registry,
        token,
        &request_header,
        &response,
    );

    let Err(e) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "expected ResponseEncodeFailed",
        ));
    };
    proptest::prop_assert!(
        matches!(e, IpcServerError::ResponseEncodeFailed),
        "expected ResponseEncodeFailed, got {e:?}"
    );
    Ok(())
}

#[test]
fn send_response_returns_error_when_header_encode_fails() -> proptest::test_runner::TestCaseResult {
    let (mut stream, _peer, poll, token) = setup_mio_stream_with_peer()?;
    let registry = poll.registry().try_clone()?;

    test_hooks::FORCE_HEADER_ENCODE_FAIL.set(true);
    let _guard = ResetOnDrop;

    let mut write_buffer = Vec::new();
    let request_header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 0);
    let response = crate::server::IpcResponse::Healthy;

    let result = send_response(
        &mut stream,
        &mut write_buffer,
        &registry,
        token,
        &request_header,
        &response,
    );

    let Err(e) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "expected ResponseEncodeFailed",
        ));
    };
    proptest::prop_assert!(
        matches!(e, IpcServerError::ResponseEncodeFailed),
        "expected ResponseEncodeFailed, got {e:?}"
    );
    Ok(())
}

#[test]
fn send_response_returns_error_when_flush_fails_non_wouldblock()
-> proptest::test_runner::TestCaseResult {
    let (mut stream, _peer, poll, token) = setup_mio_stream_with_peer()?;
    let registry = poll.registry().try_clone()?;

    test_hooks::FORCE_FLUSH_FAIL.set(true);
    let _guard = ResetOnDrop;

    let mut write_buffer = Vec::new();
    let request_header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 0);
    let response = crate::server::IpcResponse::Healthy;

    let result = send_response(
        &mut stream,
        &mut write_buffer,
        &registry,
        token,
        &request_header,
        &response,
    );

    let Err(e) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "expected ResponseWriteFailed",
        ));
    };
    proptest::prop_assert!(
        matches!(e, IpcServerError::ResponseWriteFailed { .. }),
        "expected ResponseWriteFailed, got {e:?}"
    );
    Ok(())
}

#[test]
fn send_response_returns_error_when_write_fails_broken_pipe()
-> proptest::test_runner::TestCaseResult {
    let (mut stream, peer, poll, token) = setup_mio_stream_with_peer()?;
    let registry = poll.registry().try_clone()?;
    drop(peer);

    let mut write_buffer = Vec::new();
    let request_header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 0);
    let response = crate::server::IpcResponse::Healthy;

    let result = send_response(
        &mut stream,
        &mut write_buffer,
        &registry,
        token,
        &request_header,
        &response,
    );

    let Err(e) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "expected ResponseWriteFailed after dropping peer",
        ));
    };
    proptest::prop_assert!(
        matches!(e, IpcServerError::ResponseWriteFailed { .. }),
        "expected ResponseWriteFailed, got {e:?}"
    );
    Ok(())
}
