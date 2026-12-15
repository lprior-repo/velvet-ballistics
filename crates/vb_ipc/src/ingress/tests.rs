use super::*;
use bytes::Bytes;
use std::num::NonZeroUsize;
use vb_core::{RunId, WorkflowDigest};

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
    let expected = IngressFrame {
        run_id: RunId::new(1),
        workflow: WorkflowDigest::from_bytes([0u8; 32]),
        payload: crate::BoundedPayload::new(Bytes::new(), min_max)?,
    };
    proptest::prop_assert_eq!(result, Ok(expected));
    Ok(())
}

#[test]
fn ingress_frame_new_with_payload_exactly_at_max_succeeds() -> proptest::test_runner::TestCaseResult
{
    let max = MaxPayloadBytes::DEFAULT;
    let payload = Bytes::from(vec![0u8; max.get()]);
    let result = IngressFrame::new(
        RunId::new(1),
        WorkflowDigest::from_bytes([0u8; 32]),
        payload.clone(),
        max,
    );
    let expected = IngressFrame {
        run_id: RunId::new(1),
        workflow: WorkflowDigest::from_bytes([0u8; 32]),
        payload: crate::BoundedPayload::new(payload, max)?,
    };
    proptest::prop_assert_eq!(result, Ok(expected));
    Ok(())
}

#[test]
fn memory_ingress_bounded_capacity_one_accepts_one_rejects_second()
-> proptest::test_runner::TestCaseResult {
    let capacity = QueueCapacity::new(NonZeroUsize::MIN);
    let ingress = MemoryIngress::bounded(capacity);
    let frame = IngressFrame::new(
        RunId::new(1),
        WorkflowDigest::from_bytes([0u8; 32]),
        Bytes::new(),
        MaxPayloadBytes::DEFAULT,
    )?;

    proptest::prop_assert_eq!(ingress.try_submit(frame.clone()), Ok(()));
    proptest::prop_assert!(matches!(ingress.try_submit(frame), Err(IpcError::Full)));
    Ok(())
}

#[test]
fn memory_ingress_try_recv_on_empty_queue_returns_none() -> proptest::test_runner::TestCaseResult {
    let capacity = QueueCapacity::new(NonZeroUsize::MIN);
    let ingress = MemoryIngress::bounded(capacity);
    proptest::prop_assert_eq!(ingress.try_recv(), Ok(None));
    Ok(())
}

#[test]
fn memory_ingress_try_recv_returns_items_in_fifo_order() -> proptest::test_runner::TestCaseResult {
    let capacity = QueueCapacity::new(
        NonZeroUsize::new(2)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("zero capacity"))?,
    );
    let ingress = MemoryIngress::bounded(capacity);
    let frame1 = IngressFrame::new(
        RunId::new(1),
        WorkflowDigest::from_bytes([0u8; 32]),
        Bytes::from_static(b"first"),
        MaxPayloadBytes::DEFAULT,
    )?;
    let frame2 = IngressFrame::new(
        RunId::new(2),
        WorkflowDigest::from_bytes([0u8; 32]),
        Bytes::from_static(b"second"),
        MaxPayloadBytes::DEFAULT,
    )?;

    ingress.try_submit(frame1.clone())?;
    ingress.try_submit(frame2.clone())?;

    proptest::prop_assert_eq!(ingress.try_recv(), Ok(Some(frame1)));
    proptest::prop_assert_eq!(ingress.try_recv(), Ok(Some(frame2)));
    proptest::prop_assert_eq!(ingress.try_recv(), Ok(None));
    Ok(())
}

#[test]
fn memory_ingress_producer_handle_preserves_queued_frames() -> proptest::test_runner::TestCaseResult
{
    let capacity = QueueCapacity::new(
        NonZeroUsize::new(2)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("zero capacity"))?,
    );
    let ingress = MemoryIngress::bounded(capacity);
    let producer = ingress.producer();
    let first = IngressFrame::new(
        RunId::new(1),
        WorkflowDigest::from_bytes([0u8; 32]),
        Bytes::from_static(b"first"),
        MaxPayloadBytes::DEFAULT,
    )?;
    let second = IngressFrame::new(
        RunId::new(2),
        WorkflowDigest::from_bytes([0u8; 32]),
        Bytes::from_static(b"second"),
        MaxPayloadBytes::DEFAULT,
    )?;

    proptest::prop_assert_eq!(ingress.try_submit(first.clone()), Ok(()));
    proptest::prop_assert_eq!(producer.try_submit(second.clone()), Ok(()));

    proptest::prop_assert_eq!(ingress.try_recv(), Ok(Some(first)));
    proptest::prop_assert_eq!(ingress.try_recv(), Ok(Some(second)));
    proptest::prop_assert_eq!(ingress.try_recv(), Ok(None));
    Ok(())
}

#[test]
fn cloned_producer_handles_share_queue_backpressure() -> proptest::test_runner::TestCaseResult {
    let capacity = QueueCapacity::new(NonZeroUsize::MIN);
    let ingress = MemoryIngress::bounded(capacity);
    let first_producer = ingress.producer();
    let second_producer = first_producer.clone();
    let first = IngressFrame::new(
        RunId::new(1),
        WorkflowDigest::from_bytes([0u8; 32]),
        Bytes::from_static(b"first"),
        MaxPayloadBytes::DEFAULT,
    )?;
    let second = IngressFrame::new(
        RunId::new(2),
        WorkflowDigest::from_bytes([0u8; 32]),
        Bytes::from_static(b"second"),
        MaxPayloadBytes::DEFAULT,
    )?;

    proptest::prop_assert_eq!(first_producer.try_submit(first.clone()), Ok(()));
    proptest::prop_assert_eq!(
        second_producer.try_submit(second.clone()),
        Err(IpcError::Full)
    );
    proptest::prop_assert_eq!(ingress.try_recv(), Ok(Some(first)));
    proptest::prop_assert_eq!(second_producer.try_submit(second.clone()), Ok(()));
    proptest::prop_assert_eq!(ingress.try_recv(), Ok(Some(second)));
    Ok(())
}

#[test]
fn producer_handle_try_submit_returns_disconnected_after_receiver_drop()
-> proptest::test_runner::TestCaseResult {
    let capacity = QueueCapacity::new(NonZeroUsize::MIN);
    let ingress = MemoryIngress::bounded(capacity);
    let producer = ingress.producer();
    let frame = IngressFrame::new(
        RunId::new(1),
        WorkflowDigest::from_bytes([0u8; 32]),
        Bytes::from_static(b"frame"),
        MaxPayloadBytes::DEFAULT,
    )?;

    drop(ingress);

    proptest::prop_assert_eq!(producer.try_submit(frame), Err(IpcError::Disconnected));
    Ok(())
}

#[test]
fn memory_ingress_recv_returns_disconnected_after_sender_drop()
-> proptest::test_runner::TestCaseResult {
    let capacity = QueueCapacity::new(NonZeroUsize::MIN);
    let mut ingress = MemoryIngress::bounded(capacity);
    ingress.disconnect_sender();
    proptest::prop_assert!(matches!(ingress.try_recv(), Err(IpcError::Disconnected)));
    Ok(())
}
