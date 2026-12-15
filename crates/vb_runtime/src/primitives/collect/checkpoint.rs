#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use vb_core::ids::{ListId, RunId, SlotIdx};

use super::CollectPaginationState;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectStatesCheckpointV1 {
    pub entries: Vec<CollectPaginationState>,
    pub lineages: Vec<CollectPageLineageCheckpointV1>,
    pub total_items_consumed: u64,
    pub total_pages_delivered: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectPageLineageCheckpointV1 {
    pub run_id: RunId,
    pub collector_slot: SlotIdx,
    pub previous_page: Option<ListId>,
    pub stale_pages: Vec<ListId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectStatesCheckpointV1Error {
    DuplicateEntry,
    DuplicateLineage,
    OrphanLineage,
}

#[cfg(test)]
mod tests {
    use super::super::CollectStates;
    use super::{CollectStatesCheckpointV1, CollectStatesCheckpointV1Error};
    use crate::primitives::collect::CollectPaginationState;
    use vb_core::ids::{ListId, RunId, SlotIdx};

    fn state(run: RunId, collector_slot: SlotIdx) -> CollectPaginationState {
        CollectPaginationState {
            run_id: run,
            collector_slot,
            source: ListId::new(1),
            current_page: ListId::new(3),
            cursor: 4,
            page_size: 5,
            item_count: 10,
            limit: 20,
            time_limit_ms: Some(100),
            start_millis: 77,
        }
    }

    #[test]
    fn collect_checkpoint_roundtrips_canonical_state_and_lineage()
    -> proptest::test_runner::TestCaseResult {
        let mut states = CollectStates::new();
        states
            .upsert(state(RunId::new(7), SlotIdx::new(2)))
            .map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!(
                    "first state setup failed: {error}"
                ))
            })?;
        states
            .upsert(state(RunId::new(3), SlotIdx::new(1)))
            .map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!(
                    "second state setup failed: {error}"
                ))
            })?;
        states
            .upsert(CollectPaginationState {
                current_page: ListId::new(8),
                ..state(RunId::new(7), SlotIdx::new(2))
            })
            .map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("lineage setup failed: {error}"))
            })?;
        states
            .upsert(CollectPaginationState {
                current_page: ListId::new(9),
                ..state(RunId::new(7), SlotIdx::new(2))
            })
            .map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("lineage setup failed: {error}"))
            })?;

        let checkpoint = states.checkpoint_v1();
        let bytes = postcard::to_allocvec(&checkpoint).map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("checkpoint encode failed: {error}"))
        })?;
        let decoded = postcard::from_bytes(&bytes).map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("checkpoint decode failed: {error}"))
        })?;
        let restored = CollectStates::from_checkpoint_v1(decoded).map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!(
                "checkpoint restore failed: {error:?}"
            ))
        })?;

        proptest::prop_assert_eq!(restored.checkpoint_v1(), checkpoint);
        Ok(())
    }

    #[test]
    fn collect_checkpoint_rejects_orphan_lineage() {
        let checkpoint = CollectStatesCheckpointV1 {
            entries: Vec::new(),
            total_items_consumed: 0,
            total_pages_delivered: 0,
            lineages: vec![super::CollectPageLineageCheckpointV1 {
                run_id: RunId::new(1),
                collector_slot: SlotIdx::new(0),
                previous_page: None,
                stale_pages: Vec::new(),
            }],
        };

        assert_eq!(
            CollectStates::from_checkpoint_v1(checkpoint),
            Err(CollectStatesCheckpointV1Error::OrphanLineage)
        );
    }
}

#[cfg(test)]
mod total_tests {
    use super::super::{CollectPaginationState, CollectStates};
    use super::CollectStatesCheckpointV1;
    use vb_core::ids::{ListId, RunId, SlotIdx};

    fn state(run: RunId, collector_slot: SlotIdx, cursor: usize) -> CollectPaginationState {
        CollectPaginationState {
            run_id: run,
            collector_slot,
            source: ListId::new(1),
            current_page: ListId::new(3),
            cursor,
            page_size: 5,
            item_count: 10,
            limit: 20,
            time_limit_ms: None,
            start_millis: 77,
        }
    }

    #[test]
    fn collect_checkpoint_roundtrips_total_items_consumed() -> proptest::test_runner::TestCaseResult
    {
        let mut states = CollectStates::new();
        states
            .upsert(state(RunId::new(7), SlotIdx::new(2), 4))
            .map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("first upsert failed: {error}"))
            })?;
        states
            .upsert(state(RunId::new(3), SlotIdx::new(1), 6))
            .map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("second upsert failed: {error}"))
            })?;
        states.remove(RunId::new(3), SlotIdx::new(1));
        let checkpoint = states.checkpoint_v1();
        proptest::prop_assert_eq!(checkpoint.total_items_consumed, 10);
        let bytes = postcard::to_allocvec(&checkpoint).map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("checkpoint encode failed: {error}"))
        })?;
        let decoded = postcard::from_bytes(&bytes).map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("checkpoint decode failed: {error}"))
        })?;
        let restored = CollectStates::from_checkpoint_v1(decoded).map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!(
                "checkpoint restore failed: {error:?}"
            ))
        })?;
        proptest::prop_assert_eq!(restored.total_items_consumed(), 10);
        proptest::prop_assert_eq!(restored.checkpoint_v1(), checkpoint);
        Ok(())
    }

    #[test]
    fn collect_checkpoint_without_total_field_fails_closed() -> proptest::test_runner::TestCaseResult
    {
        #[derive(serde::Serialize)]
        struct OldCheckpoint {
            entries: Vec<CollectPaginationState>,
            lineages: Vec<super::CollectPageLineageCheckpointV1>,
        }
        let old = OldCheckpoint {
            entries: vec![state(RunId::new(7), SlotIdx::new(2), 4)],
            lineages: Vec::new(),
        };
        let bytes = postcard::to_allocvec(&old).map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!(
                "old checkpoint encode failed: {error}"
            ))
        })?;
        let decoded: Result<CollectStatesCheckpointV1, _> = postcard::from_bytes(&bytes);
        proptest::prop_assert_eq!(decoded.is_err(), true);
        Ok(())
    }

    fn page_state(
        run: RunId,
        collector_slot: SlotIdx,
        current_page: u32,
    ) -> CollectPaginationState {
        CollectPaginationState {
            run_id: run,
            collector_slot,
            source: ListId::new(1),
            current_page: ListId::new(current_page),
            cursor: 4,
            page_size: 5,
            item_count: 10,
            limit: 20,
            time_limit_ms: None,
            start_millis: 77,
        }
    }

    #[test]
    fn collect_checkpoint_roundtrips_total_pages_delivered() -> proptest::test_runner::TestCaseResult
    {
        let mut states = CollectStates::new();
        states
            .upsert(page_state(RunId::new(7), SlotIdx::new(2), 3))
            .map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("first upsert failed: {error}"))
            })?;
        states
            .upsert(page_state(RunId::new(7), SlotIdx::new(2), 8))
            .map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("second upsert failed: {error}"))
            })?;
        states
            .upsert(page_state(RunId::new(3), SlotIdx::new(1), 3))
            .map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("third upsert failed: {error}"))
            })?;
        states.remove(RunId::new(3), SlotIdx::new(1));
        let checkpoint = states.checkpoint_v1();
        proptest::prop_assert_eq!(checkpoint.total_pages_delivered, 3);
        let bytes = postcard::to_allocvec(&checkpoint).map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("checkpoint encode failed: {error}"))
        })?;
        let decoded = postcard::from_bytes(&bytes).map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("checkpoint decode failed: {error}"))
        })?;
        let restored = CollectStates::from_checkpoint_v1(decoded).map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!(
                "checkpoint restore failed: {error:?}"
            ))
        })?;
        proptest::prop_assert_eq!(restored.total_pages_delivered(), 3);
        proptest::prop_assert_eq!(restored.checkpoint_v1(), checkpoint);
        Ok(())
    }

    #[test]
    fn collect_checkpoint_without_pages_field_fails_closed() -> proptest::test_runner::TestCaseResult
    {
        #[derive(serde::Serialize)]
        struct OldCheckpoint {
            entries: Vec<CollectPaginationState>,
            lineages: Vec<super::CollectPageLineageCheckpointV1>,
            total_items_consumed: u64,
        }
        let old = OldCheckpoint {
            entries: vec![page_state(RunId::new(7), SlotIdx::new(2), 3)],
            lineages: Vec::new(),
            total_items_consumed: 4,
        };
        let bytes = postcard::to_allocvec(&old).map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!(
                "old checkpoint encode failed: {error}"
            ))
        })?;
        let decoded: Result<CollectStatesCheckpointV1, _> = postcard::from_bytes(&bytes);
        proptest::prop_assert_eq!(decoded.is_err(), true);
        Ok(())
    }
}
