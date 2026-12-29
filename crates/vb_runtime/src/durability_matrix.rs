#![forbid(unsafe_code)]

use vb_storage::RecordKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StoragePartition {
    RuntimeJournal,
    ActionJournal,
    TimerJournal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AckPoint {
    AfterJournalAppend,
    BeforeJournalAppend,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurabilityRow {
    pub primitive: &'static str,
    pub compiled_node_kind: &'static str,
    pub journal_events: &'static [RecordKind],
    pub storage_partition: StoragePartition,
    pub ack_point: AckPoint,
    pub replay_assertion: &'static str,
    pub test_evidence: &'static [&'static str],
}

pub const REQUIRED_PRIMITIVES: &[&str] = &[
    "set",
    "do",
    "choose",
    "for_each",
    "parallel",
    "collect",
    "aggregate",
    "repeat",
    "wait",
    "ask",
    "finish",
];

/// Ordered records for one successful execution of the named node in the
/// integration fixtures. Loop rows describe entry with one item, not the latch.
/// Do and wait resume via their completion records, not a separate StepSucceeded.
pub const DURABILITY_MATRIX: &[DurabilityRow] = &[
    DurabilityRow {
        primitive: "set",
        compiled_node_kind: "SetConst",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::SlotWritten,
            RecordKind::StepSucceeded,
        ],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay reproduces the same slot value and advances PC",
        test_evidence: &[
            "crates/vb_runtime/src/shard/tests.rs",
            "crates/vb_runtime/tests/durability_matrix_integration.rs",
        ],
    },
    DurabilityRow {
        primitive: "do",
        compiled_node_kind: "Do",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::ActionScheduledTicket,
            RecordKind::ActionCompletedEnvelope,
        ],
        storage_partition: StoragePartition::ActionJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay re-schedules action and reaches same completion state",
        test_evidence: &[
            "crates/vb_runtime/src/shard/tests.rs",
            "crates/vb_runtime/tests/durability_matrix_integration.rs",
        ],
    },
    DurabilityRow {
        primitive: "choose",
        compiled_node_kind: "ChooseSlot",
        journal_events: &[RecordKind::StepStarted, RecordKind::StepSucceeded],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay selects the same branch and advances PC",
        test_evidence: &[
            "crates/vb_runtime/src/shard/tests.rs",
            "crates/vb_runtime/tests/durability_matrix_integration.rs",
        ],
    },
    DurabilityRow {
        primitive: "for_each",
        compiled_node_kind: "ForEachStart",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::SlotWritten,
            RecordKind::StepSucceeded,
        ],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay iterates the same items in the same order",
        test_evidence: &[
            "crates/vb_runtime/src/shard/tests.rs",
            "crates/vb_runtime/tests/durability_matrix_integration.rs",
        ],
    },
    DurabilityRow {
        primitive: "parallel",
        compiled_node_kind: "TogetherStart",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::SlotWritten,
            RecordKind::StepSucceeded,
        ],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay executes branches in the same order",
        test_evidence: &[
            "crates/vb_runtime/src/shard/tests.rs",
            "crates/vb_runtime/tests/durability_matrix_integration.rs",
        ],
    },
    DurabilityRow {
        primitive: "collect",
        compiled_node_kind: "CollectStart",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::SlotWritten,
            RecordKind::StepSucceeded,
        ],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay collects the same pages and produces identical output",
        test_evidence: &[
            "crates/vb_runtime/src/shard/tests.rs",
            "crates/vb_runtime/tests/durability_matrix_integration.rs",
        ],
    },
    DurabilityRow {
        primitive: "aggregate",
        compiled_node_kind: "ReduceStart",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::SlotWritten,
            RecordKind::SlotWritten,
            RecordKind::SlotWritten,
            RecordKind::StepSucceeded,
        ],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay reduces the same items to the same accumulator",
        test_evidence: &[
            "crates/vb_runtime/src/shard/tests.rs",
            "crates/vb_runtime/tests/durability_matrix_integration.rs",
        ],
    },
    DurabilityRow {
        primitive: "repeat",
        compiled_node_kind: "RepeatStart",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::SlotWritten,
            RecordKind::StepSucceeded,
        ],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay repeats the same number of iterations",
        test_evidence: &[
            "crates/vb_runtime/src/shard/tests.rs",
            "crates/vb_runtime/tests/durability_matrix_integration.rs",
        ],
    },
    DurabilityRow {
        primitive: "wait",
        compiled_node_kind: "WaitUntil",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::WaitScheduled,
            RecordKind::WaitResolved,
        ],
        storage_partition: StoragePartition::TimerJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay resumes from the same timer expiration",
        test_evidence: &[
            "crates/vb_runtime/src/shard/tests.rs",
            "crates/vb_runtime/tests/durability_matrix_integration.rs",
        ],
    },
    DurabilityRow {
        primitive: "ask",
        compiled_node_kind: "Ask",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::AskScheduled,
            RecordKind::SlotWritten,
            RecordKind::AskAnswered,
            RecordKind::StepSucceeded,
        ],
        storage_partition: StoragePartition::TimerJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay reproduces the same answer slot value and resumes PC",
        test_evidence: &[
            "crates/vb_runtime/src/shard/tests.rs",
            "crates/vb_runtime/tests/durability_matrix_integration.rs",
        ],
    },
    DurabilityRow {
        primitive: "finish",
        compiled_node_kind: "Finish",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::StepSucceeded,
            RecordKind::RunFinished,
        ],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay terminates with the same result slot",
        test_evidence: &[
            "crates/vb_runtime/src/shard/tests.rs",
            "crates/vb_runtime/tests/durability_matrix_integration.rs",
        ],
    },
];

#[cfg(test)]
#[path = "durability_matrix/tests.rs"]
mod tests;
