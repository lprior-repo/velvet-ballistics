#![forbid(unsafe_code)]

use bytes::Bytes;
use proptest::prelude::*;
use std::num::NonZeroUsize;

use vb_core::{RunId, WorkflowDigest};

use crate::bounded::{BoundedPayload, MaxPayloadBytes, QueueCapacity};
use crate::error::IpcError;
use crate::ingress::{IngressFrame, MemoryIngress};

fn make_frame(run_id_val: u64, payload_bytes: impl AsRef<[u8]>) -> Result<IngressFrame, IpcError> {
    IngressFrame::new(
        RunId::new(run_id_val),
        WorkflowDigest::from_bytes([0u8; 32]),
        Bytes::copy_from_slice(payload_bytes.as_ref()),
        MaxPayloadBytes::DEFAULT,
    )
}

fn capacity(cap: usize) -> Result<QueueCapacity, TestCaseError> {
    Ok(QueueCapacity::new(NonZeroUsize::new(cap).ok_or_else(
        || TestCaseError::fail("capacity must be non-zero"),
    )?))
}

#[test]
fn memory_ingress_bounded_constructor_produces_memory_ingress_instance()
-> proptest::test_runner::TestCaseResult {
    let cap = NonZeroUsize::MIN;
    let queue_cap = QueueCapacity::new(cap);
    let ingress = MemoryIngress::bounded(queue_cap);

    let frame = make_frame(1, b"")?;
    proptest::prop_assert_eq!(
        ingress.try_submit(frame),
        Ok(()),
        "submit to fresh queue must succeed"
    );
    let recv_result = ingress.try_recv();
    proptest::prop_assert_eq!(
        recv_result.as_ref().map(|_| ()),
        Ok(()),
        "recv from fresh queue must succeed"
    );
    proptest::prop_assert!(
        recv_result?.is_some(),
        "recv from fresh queue must return Some(frame)"
    );
    Ok(())
}

#[test]
fn memory_ingress_bounded_with_capacity_one_succeeds() -> proptest::test_runner::TestCaseResult {
    let ingress = MemoryIngress::bounded(capacity(1)?);

    proptest::prop_assert_eq!(ingress.len(), 0, "newly created queue must be empty");
    proptest::prop_assert!(
        ingress.is_empty(),
        "newly created queue must report is_empty() == true"
    );
    Ok(())
}

#[test]
fn memory_ingress_bounded_with_various_capacities_succeeds() -> proptest::test_runner::TestCaseResult
{
    for cap in [1, 2, 8, 64, 256] {
        let ingress = MemoryIngress::bounded(capacity(cap)?);
        proptest::prop_assert_eq!(
            ingress.len(),
            0,
            "queue with capacity {} must start empty",
            cap
        );
        proptest::prop_assert!(
            ingress.is_empty(),
            "queue with capacity {cap} must report is_empty"
        );
    }
    Ok(())
}

#[test]
fn memory_ingress_try_submit_succeeds_when_queue_has_capacity()
-> proptest::test_runner::TestCaseResult {
    let ingress = MemoryIngress::bounded(capacity(1)?);
    let frame = make_frame(42, b"test-payload")?;

    let result = ingress.try_submit(frame);

    proptest::prop_assert_eq!(
        result,
        Ok(()),
        "try_submit must succeed when queue has capacity"
    );
    proptest::prop_assert_eq!(ingress.len(), 1, "len() must be 1 after one submit");
    proptest::prop_assert_eq!(
        ingress.is_empty(),
        false,
        "is_empty() must be false after submit"
    );
    proptest::prop_assert_eq!(ingress.is_empty(), false);
    Ok(())
}

#[test]
fn ingress_frame_new_returns_ingress_frame_when_payload_within_limit()
-> proptest::test_runner::TestCaseResult {
    let run_id = RunId::new(99);
    let workflow = WorkflowDigest::from_bytes([0xAB; 32]);
    let payload = Bytes::new();

    let result = IngressFrame::new(run_id, workflow, payload, MaxPayloadBytes::DEFAULT);

    proptest::prop_assert!(
        result.is_ok(),
        "IngressFrame::new must succeed for empty payload"
    );
    let frame = result?;
    proptest::prop_assert_eq!(frame.run_id(), run_id, "run_id must match exactly");
    proptest::prop_assert_eq!(frame.workflow(), workflow, "workflow must match exactly");
    proptest::prop_assert_eq!(frame.payload().bytes().len(), 0, "payload must be empty");
    Ok(())
}

#[test]
fn ingress_frame_new_returns_payload_too_large_when_payload_exceeds_limit() {
    let default_max = MaxPayloadBytes::DEFAULT.get();
    let over_limit_payload = Bytes::from(vec![0xFF_u8; default_max.saturating_add(1)]);

    let result = IngressFrame::new(
        RunId::new(1),
        WorkflowDigest::from_bytes([0u8; 32]),
        over_limit_payload,
        MaxPayloadBytes::DEFAULT,
    );

    assert_eq!(
        result,
        Err(IpcError::PayloadTooLarge {
            actual: default_max.saturating_add(1),
            limit: default_max,
        }),
        "PayloadTooLarge must carry exact actual and limit values"
    );
}

#[test]
fn ingress_frame_new_with_empty_payload_and_min_max_succeeds()
-> proptest::test_runner::TestCaseResult {
    let min_max = MaxPayloadBytes::new(NonZeroUsize::MIN);
    let result = IngressFrame::new(
        RunId::new(1),
        WorkflowDigest::from_bytes([0u8; 32]),
        Bytes::new(),
        min_max,
    );

    let expected = IngressFrame::new(
        RunId::new(1),
        WorkflowDigest::from_bytes([0u8; 32]),
        Bytes::new(),
        min_max,
    )?;
    proptest::prop_assert_eq!(
        result,
        Ok(expected),
        "empty payload with min_max must succeed"
    );
    Ok(())
}

#[test]
fn ingress_frame_new_with_payload_at_exactly_max_boundary_succeeds()
-> proptest::test_runner::TestCaseResult {
    let max = MaxPayloadBytes::DEFAULT;
    let payload = Bytes::from(vec![0u8; max.get()]);
    let result = IngressFrame::new(
        RunId::new(1),
        WorkflowDigest::from_bytes([0u8; 32]),
        payload.clone(),
        max,
    );

    let expected = IngressFrame::new(
        RunId::new(1),
        WorkflowDigest::from_bytes([0u8; 32]),
        payload,
        max,
    )?;
    proptest::prop_assert_eq!(
        result,
        Ok(expected),
        "payload at exactly max boundary must succeed"
    );
    Ok(())
}

#[test]
fn bounded_payload_new_rejects_one_over_min_limit() {
    let min = MaxPayloadBytes::new(NonZeroUsize::MIN);
    let over_by_one = Bytes::from(vec![0u8; min.get().saturating_add(1)]);

    let result = BoundedPayload::new(over_by_one, min);

    assert_eq!(
        result,
        Err(IpcError::PayloadTooLarge {
            actual: min.get().saturating_add(1),
            limit: min.get(),
        }),
        "one byte over NonZeroUsize::MIN limit must return exact PayloadTooLarge"
    );
}

#[test]
fn bounded_payload_new_accepts_empty_payload_for_any_limit() {
    let limits = [
        MaxPayloadBytes::new(NonZeroUsize::MIN),
        MaxPayloadBytes::DEFAULT,
    ];
    for limit in limits {
        let result = BoundedPayload::new(Bytes::new(), limit);
        assert!(
            result.is_ok(),
            "empty payload must be accepted with limit {:?}",
            limit
        );
    }
}

#[test]
fn memory_ingress_try_submit_returns_full_when_queue_is_at_capacity()
-> proptest::test_runner::TestCaseResult {
    let ingress = MemoryIngress::bounded(capacity(1)?);
    let frame = make_frame(1, b"first")?;
    ingress.try_submit(frame.clone())?;

    let second_frame = make_frame(2, b"second")?;
    let result = ingress.try_recv();

    proptest::prop_assert_eq!(
        result,
        Ok(Some(frame)),
        "first recv must return the original frame"
    );

    let result2 = ingress.try_submit(second_frame.clone());
    proptest::prop_assert_eq!(result2, Ok(()), "submit after recv must succeed");

    let third_frame = make_frame(3, b"third")?;
    let result3 = ingress.try_submit(third_frame);

    proptest::prop_assert_eq!(
        result3,
        Err(IpcError::Full),
        "submitting to a full queue must return IpcError::Full"
    );

    proptest::prop_assert_eq!(
        ingress.try_recv(),
        Ok(Some(second_frame)),
        "frame in queue must not be lost when Full is returned"
    );
    Ok(())
}

#[test]
fn memory_ingress_try_submit_full_is_exact_variant_not_disconnected()
-> proptest::test_runner::TestCaseResult {
    let ingress = MemoryIngress::bounded(capacity(1)?);
    let frame1 = make_frame(1, b"")?;
    let frame2 = make_frame(2, b"")?;

    ingress.try_submit(frame1)?;

    let result = ingress.try_submit(frame2);

    proptest::prop_assert_eq!(
        &result,
        &Err(IpcError::Full),
        "must be Full, not Disconnected"
    );
    proptest::prop_assert_ne!(result, Err(IpcError::Disconnected), "Full != Disconnected");
    Ok(())
}

#[test]
fn memory_ingress_try_recv_returns_fifo_order_when_queue_has_items()
-> proptest::test_runner::TestCaseResult {
    let ingress = MemoryIngress::bounded(capacity(2)?);
    let frame1 = make_frame(1, b"first")?;
    let frame2 = make_frame(2, b"second")?;
    ingress.try_submit(frame1.clone())?;
    ingress.try_submit(frame2.clone())?;

    let first = ingress.try_recv();
    let second = ingress.try_recv();

    proptest::prop_assert_eq!(
        first,
        Ok(Some(frame1.clone())),
        "first recv must return first frame"
    );
    proptest::prop_assert_eq!(
        second,
        Ok(Some(frame2.clone())),
        "second recv must return second frame"
    );

    proptest::prop_assert_eq!(ingress.len(), 0, "len() must be 0 after all dequeues");
    proptest::prop_assert!(
        ingress.is_empty(),
        "is_empty() must be true after all dequeues"
    );
    proptest::prop_assert_eq!(
        ingress.try_recv(),
        Ok(None),
        "recv on empty queue must return Ok(None)"
    );
    Ok(())
}

#[test]
fn memory_ingress_try_recv_returns_none_when_queue_is_empty()
-> proptest::test_runner::TestCaseResult {
    let ingress = MemoryIngress::bounded(capacity(1)?);

    let result = ingress.try_recv();

    proptest::prop_assert_eq!(
        &result,
        &Ok(None),
        "recv on empty queue must return Ok(None), not Err"
    );
    proptest::prop_assert_eq!(
        result.as_ref().map(|_| ()),
        Ok(()),
        "result must be Ok (not Err)"
    );
    Ok(())
}

#[test]
fn memory_ingress_try_recv_empty_differs_from_disconnected() -> proptest::test_runner::TestCaseResult
{
    let ingress = MemoryIngress::bounded(capacity(1)?);

    let empty_result = ingress.try_recv();
    proptest::prop_assert_eq!(empty_result, Ok(None), "empty queue returns Ok(None)");

    let mut disconnected_ingress = MemoryIngress::bounded(capacity(1)?);
    disconnected_ingress.disconnect_sender();
    let disc_result = disconnected_ingress.try_recv();

    proptest::prop_assert!(
        disc_result.is_err(),
        "disconnected queue must return Err, not Ok(None)"
    );
    proptest::prop_assert_eq!(disc_result, Err(IpcError::Disconnected));
    Ok(())
}

#[test]
fn memory_ingress_try_recv_returns_disconnected_when_sender_dropped()
-> proptest::test_runner::TestCaseResult {
    let mut ingress = MemoryIngress::bounded(capacity(1)?);

    ingress.disconnect_sender();

    let result = ingress.try_recv();
    proptest::prop_assert_eq!(
        result,
        Err(IpcError::Disconnected),
        "recv after sender disconnect must return IpcError::Disconnected"
    );
    Ok(())
}

#[test]
fn memory_ingress_try_recv_returns_disconnected_after_partial_submit()
-> proptest::test_runner::TestCaseResult {
    let mut ingress = MemoryIngress::bounded(capacity(2)?);
    let frame = make_frame(1, b"")?;

    ingress.try_submit(frame)?;
    ingress.disconnect_sender();

    proptest::prop_assert!(
        ingress.try_recv().is_ok(),
        "recv before disconnect signal must succeed"
    );
    proptest::prop_assert_eq!(
        ingress.try_recv(),
        Err(IpcError::Disconnected),
        "recv after sender disconnect must return Disconnected"
    );
    Ok(())
}

#[test]
fn memory_ingress_len_returns_exact_count_when_queue_has_two_frames()
-> proptest::test_runner::TestCaseResult {
    let ingress = MemoryIngress::bounded(capacity(3)?);
    proptest::prop_assert_eq!(ingress.len(), 0, "len() must be 0 on empty queue");

    let frame1 = make_frame(1, b"a")?;
    let frame2 = make_frame(2, b"b")?;
    ingress.try_submit(frame1)?;
    proptest::prop_assert_eq!(ingress.len(), 1, "len() must be 1 after 1 submit");

    ingress.try_submit(frame2)?;
    proptest::prop_assert_eq!(ingress.len(), 2, "len() must be 2 after 2 submits");

    ingress.try_recv()?;
    proptest::prop_assert_eq!(ingress.len(), 1, "len() must be 1 after 1 recv");

    ingress.try_recv()?;
    proptest::prop_assert_eq!(ingress.len(), 0, "len() must be 0 after all recv");
    Ok(())
}

#[test]
fn memory_ingress_len_never_exceeds_capacity() -> proptest::test_runner::TestCaseResult {
    let cap = 8;
    let ingress = MemoryIngress::bounded(capacity(cap)?);

    for i in 0..cap {
        let frame = make_frame(u64::try_from(i)?, b"x")?;
        let result = ingress.try_submit(frame);
        proptest::prop_assert_eq!(result, Ok(()), "submit {} must succeed", i);
    }

    proptest::prop_assert_eq!(
        ingress.len(),
        cap,
        "len() must equal capacity, not exceed it"
    );

    let extra = make_frame(999, b"")?;
    proptest::prop_assert_eq!(ingress.try_submit(extra), Err(IpcError::Full));
    proptest::prop_assert_eq!(ingress.len(), cap, "len() must not increase past capacity");
    Ok(())
}

#[test]
fn memory_ingress_is_empty_returns_true_when_queue_has_no_frames()
-> proptest::test_runner::TestCaseResult {
    let ingress = MemoryIngress::bounded(capacity(1)?);
    proptest::prop_assert_eq!(ingress.len(), 0, "new queue must be empty");
    proptest::prop_assert_eq!(ingress.is_empty(), true);
    proptest::prop_assert_eq!(ingress.len(), 0);
    Ok(())
}

#[test]
fn memory_ingress_is_empty_returns_false_when_queue_has_one_frame()
-> proptest::test_runner::TestCaseResult {
    let ingress = MemoryIngress::bounded(capacity(1)?);
    let frame = make_frame(1, b"")?;
    ingress.try_submit(frame)?;

    proptest::prop_assert_eq!(ingress.len(), 1, "queue with 1 frame must not be empty");
    proptest::prop_assert_eq!(ingress.is_empty(), false);
    proptest::prop_assert_eq!(ingress.len(), 1);
    Ok(())
}

#[test]
fn memory_ingress_is_empty_equals_len_zero_invariant() -> proptest::test_runner::TestCaseResult {
    let ingress = MemoryIngress::bounded(capacity(4)?);

    proptest::prop_assert_eq!(ingress.is_empty(), matches!(ingress.len(), 0));

    let frame = make_frame(1, b"")?;
    ingress.try_submit(frame)?;
    proptest::prop_assert_eq!(ingress.is_empty(), matches!(ingress.len(), 0));

    ingress.try_recv()?;
    proptest::prop_assert_eq!(ingress.is_empty(), matches!(ingress.len(), 0));
    Ok(())
}

#[test]
fn ingress_frame_new_accepts_single_byte_payloads_within_limit() {
    for byte in [0x00u8, 0x7F, 0x80, 0xFF] {
        let payload = Bytes::copy_from_slice(&[byte]);
        let result = IngressFrame::new(
            RunId::new(1),
            WorkflowDigest::from_bytes([0u8; 32]),
            payload,
            MaxPayloadBytes::DEFAULT,
        );
        assert!(
            result.is_ok(),
            "single byte 0x{:02X} must be accepted within limit",
            byte
        );
    }
}

#[test]
fn ingress_frame_new_accepts_multi_byte_payloads_within_limit() {
    let max = MaxPayloadBytes::DEFAULT.get();
    let mid_payload = Bytes::from(vec![0xCD; max / 2]);

    let result = IngressFrame::new(
        RunId::new(1),
        WorkflowDigest::from_bytes([0u8; 32]),
        mid_payload,
        MaxPayloadBytes::DEFAULT,
    );
    assert!(result.is_ok(), "mid-size payload within limit must succeed");
}

#[test]
fn ingress_frame_new_rejects_one_byte_over_limit_exact_variant() {
    let max = MaxPayloadBytes::DEFAULT.get();
    let one_over = Bytes::from(vec![0x01; max.saturating_add(1)]);

    let result = IngressFrame::new(
        RunId::new(1),
        WorkflowDigest::from_bytes([0u8; 32]),
        one_over,
        MaxPayloadBytes::DEFAULT,
    );

    assert_eq!(
        result,
        Err(IpcError::PayloadTooLarge {
            actual: max.saturating_add(1),
            limit: max,
        }),
        "one byte over limit must return exact PayloadTooLarge variant"
    );
}

#[test]
fn bounded_payload_rejects_exactly_one_over_nonzero_min_limit() {
    let min_limit = NonZeroUsize::MIN;
    let payload = Bytes::from(vec![0x42; min_limit.get().saturating_add(1)]);
    let max = MaxPayloadBytes::new(min_limit);

    let result = BoundedPayload::new(payload, max);

    assert_eq!(
        result,
        Err(IpcError::PayloadTooLarge {
            actual: min_limit.get().saturating_add(1),
            limit: min_limit.get(),
        }),
        "one over NonZeroUsize::MIN must return exact PayloadTooLarge"
    );
}

fn arb_capacity() -> impl Strategy<Value = QueueCapacity> {
    (1usize..=1024).prop_filter_map("nonzero queue capacity", |n| {
        NonZeroUsize::new(n).map(QueueCapacity::new)
    })
}

proptest! {
    #[test]
    fn fifo_order_invariant_for_submit_recv_cycle(cap in arb_capacity(), frame_count in 1..=16usize) {
        let ingress = MemoryIngress::bounded(cap);
        let capacity = cap.get().min(16);

        let submit_count = frame_count.min(capacity);
        let mut submitted = Vec::with_capacity(submit_count);
        for i in 0..submit_count {
            let frame = make_frame(u64::try_from(i)?, format!("frame-{}", i))?;
            match ingress.try_submit(frame) {
                Ok(()) => {
                    submitted.push(i);
                }
                Err(IpcError::Full) => {
                    break;
                }
                Err(e) => {
                    return Err(TestCaseError::fail(format!("unexpected error on submit: {:?}", e)));
                }
            }
        }

        let mut received = Vec::with_capacity(submitted.len());
        while let Ok(Some(_)) = ingress.try_recv() {
            received.push(());
        }

        prop_assert_eq!(
            submitted.len(),
            received.len(),
            "all successfully submitted frames must be received (no loss)"
        );
    }

    #[test]
    fn is_empty_len_zero_invariant_after_mixed_operations(cap in arb_capacity()) {
        let ingress = MemoryIngress::bounded(cap);
        let capacity = cap.get();

        let mut expected_empty = true;
        prop_assert_eq!(ingress.is_empty(), expected_empty);
        prop_assert_eq!(matches!(ingress.len(), 0), expected_empty);

        for i in 0..capacity.min(8) {
            let frame = make_frame(u64::try_from(i)?, b"")?;
            let submit_result = ingress.try_submit(frame);
            match submit_result {
                Ok(()) => {
                    expected_empty = false;
                    prop_assert_eq!(ingress.is_empty(), expected_empty);
                    prop_assert_eq!(matches!(ingress.len(), 0), expected_empty);
                }
                Err(IpcError::Full) => {
                    while let Ok(Some(_)) = ingress.try_recv() {
                    }
                    expected_empty = true;
                    prop_assert_eq!(ingress.is_empty(), expected_empty);
                    prop_assert_eq!(matches!(ingress.len(), 0), expected_empty);
                }
                Err(e) => {
                    return Err(TestCaseError::fail(format!("unexpected error: {:?}", e)));
                }
            }
        }
    }

    #[test]
    fn len_exact_count_invariant_after_every_submit(cap in arb_capacity()) {
        let ingress = MemoryIngress::bounded(cap);
        let capacity = cap.get().min(8);

        for i in 0..capacity {
            let frame = make_frame(u64::try_from(i)?, b"")?;
            let submit_result = ingress.try_submit(frame);
            match submit_result {
                Ok(()) => {
                    prop_assert_eq!(
                        ingress.len(),
                        i.checked_add(1).ok_or_else(|| TestCaseError::fail("submit count overflow"))?,
                        "len() must equal number of successful submits"
                    );
                }
                Err(IpcError::Full) => {
                    prop_assert_eq!(
                        ingress.len(),
                        capacity,
                        "len() must equal capacity when queue is full"
                    );
                    break;
                }
                Err(e) => {
                    return Err(TestCaseError::fail(format!("unexpected error: {:?}", e)));
                }
            }
        }
    }
}

#[test]
fn capacity_one_full_empty_signaling_invariant() -> proptest::test_runner::TestCaseResult {
    let ingress = MemoryIngress::bounded(capacity(1)?);

    let frame1 = make_frame(1, b"first")?;
    let frame2 = make_frame(2, b"second")?;

    let r1 = ingress.try_submit(frame1.clone());
    proptest::prop_assert_eq!(r1, Ok(()), "first submit on capacity-1 must succeed");

    let r2 = ingress.try_submit(frame2.clone());
    proptest::prop_assert_eq!(
        r2,
        Err(IpcError::Full),
        "second submit on full queue must return Full"
    );

    let r3 = ingress.try_recv();
    proptest::prop_assert_eq!(r3, Ok(Some(frame1)), "first recv must return first frame");

    let r4 = ingress.try_recv();
    proptest::prop_assert_eq!(r4, Ok(None), "second recv on empty queue must return None");
    Ok(())
}

#[test]
fn submit_capacity_plus_one_produces_exactly_one_full_error()
-> proptest::test_runner::TestCaseResult {
    let cap = 4;
    let ingress = MemoryIngress::bounded(capacity(cap)?);
    let mut success_count = 0;
    let mut full_count = 0;

    for i in 0..(cap + 1) {
        let frame = make_frame(u64::try_from(i)?, b"")?;
        match ingress.try_submit(frame) {
            Ok(()) => {
                success_count += 1;
            }
            Err(IpcError::Full) => {
                full_count += 1;
            }
            Err(e) => {
                return Err(TestCaseError::fail(format!("unexpected error: {:?}", e)));
            }
        }
    }

    proptest::prop_assert_eq!(success_count, cap, "exactly capacity submits must succeed");
    proptest::prop_assert_eq!(full_count, 1, "exactly one submit must fail with Full");
    proptest::prop_assert_eq!(ingress.len(), cap, "queue must be full after cap submits");
    Ok(())
}

#[test]
fn recv_on_empty_never_returns_unexpected_error_variant() -> proptest::test_runner::TestCaseResult {
    let ingress = MemoryIngress::bounded(capacity(1)?);
    let result = ingress.try_recv();

    match result {
        Ok(None) => {}
        Ok(Some(_)) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "empty queue must not return a frame",
            ));
        }
        Err(IpcError::Disconnected) => {}
        Err(e) => {
            return Err(TestCaseError::fail(format!(
                "empty recv must not return error variant {:?}",
                e
            )));
        }
    }
    Ok(())
}

#[test]
fn disconnected_recv_never_returns_ok_or_full() -> proptest::test_runner::TestCaseResult {
    let mut ingress = MemoryIngress::bounded(capacity(1)?);
    ingress.disconnect_sender();

    let result = ingress.try_recv();

    match result {
        Err(IpcError::Disconnected) => {}
        Ok(Some(_)) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "disconnected queue must not return a frame",
            ));
        }
        Ok(None) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "disconnected queue must not return Ok(None)",
            ));
        }
        Err(IpcError::Full) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "disconnected queue must not return Full",
            ));
        }
        Err(_) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "disconnected queue returned unexpected error",
            ));
        }
    }
    Ok(())
}
