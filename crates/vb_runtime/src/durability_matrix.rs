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

pub const DURABILITY_MATRIX: &[DurabilityRow] = &[
    DurabilityRow {
        primitive: "set",
        compiled_node_kind: "SetConst",
        journal_events: &[RecordKind::StepStarted, RecordKind::SlotWritten],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay reproduces the same slot value and advances PC",
        test_evidence: &["crates/vb_runtime/src/shard/tests.rs"],
    },
    DurabilityRow {
        primitive: "do",
        compiled_node_kind: "Do",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::ActionScheduled,
            RecordKind::ActionCompleted,
            RecordKind::SlotWritten,
        ],
        storage_partition: StoragePartition::ActionJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay re-schedules action and reaches same completion state",
        test_evidence: &["crates/vb_runtime/src/shard/tests.rs"],
    },
    DurabilityRow {
        primitive: "choose",
        compiled_node_kind: "Choose",
        journal_events: &[RecordKind::StepStarted, RecordKind::SlotWritten],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay selects the same branch and advances PC",
        test_evidence: &["crates/vb_runtime/src/shard/tests.rs"],
    },
    DurabilityRow {
        primitive: "for_each",
        compiled_node_kind: "ForEach",
        journal_events: &[RecordKind::StepStarted, RecordKind::SlotWritten],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay iterates the same items in the same order",
        test_evidence: &["crates/vb_runtime/src/shard/tests.rs"],
    },
    DurabilityRow {
        primitive: "parallel",
        compiled_node_kind: "Together",
        journal_events: &[RecordKind::StepStarted, RecordKind::SlotWritten],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay executes branches in the same order",
        test_evidence: &["crates/vb_runtime/src/shard/tests.rs"],
    },
    DurabilityRow {
        primitive: "collect",
        compiled_node_kind: "Collect",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::SlotWritten,
            RecordKind::SlotWritten,
        ],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay collects the same pages and produces identical output",
        test_evidence: &["crates/vb_runtime/src/shard/tests.rs"],
    },
    DurabilityRow {
        primitive: "aggregate",
        compiled_node_kind: "Reduce",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::SlotWritten,
            RecordKind::SlotWritten,
        ],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay reduces the same items to the same accumulator",
        test_evidence: &["crates/vb_runtime/src/shard/tests.rs"],
    },
    DurabilityRow {
        primitive: "repeat",
        compiled_node_kind: "Repeat",
        journal_events: &[RecordKind::StepStarted, RecordKind::SlotWritten],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay repeats the same number of iterations",
        test_evidence: &["crates/vb_runtime/src/shard/tests.rs"],
    },
    DurabilityRow {
        primitive: "wait",
        compiled_node_kind: "WaitUntil",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::WaitScheduled,
            RecordKind::SlotWritten,
        ],
        storage_partition: StoragePartition::TimerJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay resumes from the same timer expiration",
        test_evidence: &["crates/vb_runtime/src/shard/tests.rs"],
    },
    DurabilityRow {
        primitive: "ask",
        compiled_node_kind: "Ask",
        journal_events: &[
            RecordKind::StepStarted,
            RecordKind::AskScheduled,
            RecordKind::AskAnswered,
            RecordKind::SlotWritten,
            RecordKind::SlotWritten,
        ],
        storage_partition: StoragePartition::TimerJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay reproduces the same answer slot value and resumes PC",
        test_evidence: &["crates/vb_runtime/src/shard/tests.rs"],
    },
    DurabilityRow {
        primitive: "finish",
        compiled_node_kind: "Finish",
        journal_events: &[RecordKind::StepStarted, RecordKind::RunFinished],
        storage_partition: StoragePartition::RuntimeJournal,
        ack_point: AckPoint::AfterJournalAppend,
        replay_assertion: "Replay terminates with the same result slot",
        test_evidence: &["crates/vb_runtime/src/shard/tests.rs"],
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DurabilityError {
    MissingPrimitiveRow { primitive: String },
    MissingReplayProof { primitive: String, event: String },
    AckBeforePersist { primitive: String, handler: String },
    OrphanEvent { event: String },
}

pub fn verify_matrix_completeness() -> Result<(), DurabilityError> {
    for &primitive in REQUIRED_PRIMITIVES {
        let found = DURABILITY_MATRIX
            .iter()
            .any(|row| row.primitive == primitive);
        if !found {
            return Err(DurabilityError::MissingPrimitiveRow {
                primitive: primitive.to_owned(),
            });
        }
    }
    Ok(())
}

pub fn verify_matrix_replay_proofs() -> Result<(), DurabilityError> {
    for row in DURABILITY_MATRIX {
        if row.test_evidence.is_empty() {
            return Err(DurabilityError::MissingReplayProof {
                primitive: row.primitive.to_owned(),
                event: format!("{:?}", row.journal_events.first()),
            });
        }
    }
    Ok(())
}

pub fn verify_ack_after_persist() -> Result<(), DurabilityError> {
    for row in DURABILITY_MATRIX {
        if row.ack_point == AckPoint::BeforeJournalAppend {
            return Err(DurabilityError::AckBeforePersist {
                primitive: row.primitive.to_owned(),
                handler: row.compiled_node_kind.to_owned(),
            });
        }
    }
    Ok(())
}

pub fn verify_matrix() -> Result<(), DurabilityError> {
    verify_matrix_completeness()?;
    verify_matrix_replay_proofs()?;
    verify_ack_after_persist()?;
    Ok(())
}

#[cfg(test)]
#[path = "durability_matrix/tests.rs"]
mod tests;
