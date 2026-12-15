#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::try_assert_eq;

use proptest::prelude::*;
use vb_core::RunId;
use vb_runtime::shard::{CompletionWatermark, CompletionWatermarkError};

#[test]
fn completing_prefix_in_order_drains_each_sequence() {
    let run = RunId::new(11);
    let mut watermark = CompletionWatermark::new(run, 4, 4);

    let first = watermark.complete(run, 1);
    assert_eq!(
        first.map(|drain| (drain.boundary, drain.drained.into_vec())),
        Ok((1, vec![1]))
    );

    let second = watermark.complete(run, 2);
    assert_eq!(
        second.map(|drain| (drain.boundary, drain.drained.into_vec())),
        Ok((2, vec![2]))
    );
}

#[test]
fn out_of_order_completion_waits_for_gap_then_drains_prefix() {
    let run = RunId::new(12);
    let mut watermark = CompletionWatermark::new(run, 4, 4);

    let gap = watermark.complete(run, 2);
    assert_eq!(
        gap.map(|drain| (drain.boundary, drain.drained.into_vec())),
        Ok((0, Vec::new()))
    );
    assert_eq!(watermark.pending_len(), 1);

    let prefix = watermark.complete(run, 1);
    assert_eq!(
        prefix.map(|drain| (drain.boundary, drain.drained.into_vec())),
        Ok((2, vec![1, 2]))
    );
    assert_eq!(watermark.pending_len(), 0);
}

#[test]
fn duplicate_completion_does_not_double_drain() {
    let run = RunId::new(13);
    let mut watermark = CompletionWatermark::new(run, 4, 4);

    assert!(watermark.complete(run, 1).is_ok());
    assert_eq!(
        watermark.complete(run, 1),
        Err(CompletionWatermarkError::Duplicate { seq: 1 })
    );
    assert_eq!(watermark.boundary(), 1);
}

#[test]
fn invalid_sequence_and_capacity_return_typed_errors() {
    let run = RunId::new(14);
    let mut watermark = CompletionWatermark::new(run, 1, 1);

    assert_eq!(
        watermark.complete(run, 0),
        Err(CompletionWatermarkError::InvalidSequence { seq: 0 })
    );
    assert_eq!(
        watermark.register_waiter(0),
        Err(CompletionWatermarkError::InvalidSequence { seq: 0 })
    );
    assert_eq!(watermark.register_waiter(2), Ok(()));
    assert_eq!(
        watermark.register_waiter(3),
        Err(CompletionWatermarkError::QueueFull { capacity: 1 })
    );
}

#[test]
fn large_boundary_sequence_does_not_overflow() {
    let run = RunId::new(15);
    let mut watermark = CompletionWatermark::from_boundary(run, u64::MAX - 1, 1, 1);
    let result = watermark.complete(run, u64::MAX);

    assert_eq!(
        result.map(|drain| (drain.boundary, drain.drained.into_vec())),
        Ok((u64::MAX, vec![u64::MAX]))
    );
    assert_eq!(
        watermark.complete(run, u64::MAX),
        Err(CompletionWatermarkError::Duplicate { seq: u64::MAX })
    );
}

proptest! {
    #[test]
    fn completion_watermark_boundary_never_decreases(seq_values in prop::collection::vec(1_u64..=8, 1..16)) {
        let run = RunId::new(16);
        let mut watermark = CompletionWatermark::new(run, 8, 8);
        let mut previous = watermark.boundary();

        for seq in seq_values {
            let update = watermark.complete(run, seq);
 if let Err(error) = update {prop_assert_eq!(error,CompletionWatermarkError::Duplicate {seq});}
            prop_assert!(watermark.boundary() >= previous);
            previous = watermark.boundary();
        }
    }
}

#[test]
fn contiguous_completion_admitted_without_pending_capacity()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(20);
    let mut watermark = CompletionWatermark::new(run, 1, 1);
    watermark.complete(run, 2)?;
    try_assert_eq!(watermark.pending_len(), 1)?;
    let drain = watermark.complete(run, 1)?;
    try_assert_eq!(drain.boundary, 2)?;
    try_assert_eq!(drain.drained.into_vec(), vec![1, 2])?;
    try_assert_eq!(watermark.boundary(), 2)?;
    try_assert_eq!(watermark.pending_len(), 0)?;
    Ok(())
}

#[test]
fn noncontiguous_completion_rejected_when_pending_full()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(21);
    let mut watermark = CompletionWatermark::new(run, 1, 1);
    watermark.complete(run, 2)?;
    try_assert_eq!(
        watermark.complete(run, 4),
        Err(CompletionWatermarkError::QueueFull { capacity: 1 })
    )?;
    try_assert_eq!(watermark.pending_len(), 1)?;

    Ok(())
}

#[test]
fn contiguous_completion_satisfies_waiter_and_cascades()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(22);
    let mut watermark = CompletionWatermark::new(run, 1, 1);
    watermark.complete(run, 3)?;
    try_assert_eq!(watermark.register_waiter(1), Ok(()))?;
    let drain = watermark.complete(run, 1)?;
    try_assert_eq!(drain.boundary, 1)?;
    try_assert_eq!(drain.drained.into_vec(), vec![1])?;
    try_assert_eq!(watermark.waiter_len(), 0)?;
    try_assert_eq!(watermark.pending_len(), 1)?;
    Ok(())
}
