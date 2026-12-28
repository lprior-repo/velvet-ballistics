const CALLS: [&str; 3] = ["index_identity::identify", "index_identity::same_owner", "index_identity::same_field"];

#[path = "crates/vb_storage/src/index_records.rs"]
mod indexes {
pub(crate) fn read_status(
    bytes: &[u8],
    state: IndexStatusState,
    run: RunId,
) -> Result<IndexStatusRecord, JournalError> {
    let record = decode::<IndexStatusRecord>(bytes, run)?;
    // Check the owner before the fallible custom-byte conversion.
    if !index_identity::same_owner(record.run_id.get(), run.get()) {
        return Err(mismatch(KEYSPACE_INDEX_STATUS, "run_id"));
    }
    if !index_identity::same_field(u64::from(record.state), u64::from(state.to_u8_checked()?)) {
        return Err(mismatch(KEYSPACE_INDEX_STATUS, "state"));
    }
    Ok(record)
}

pub(crate) fn read_workflow(
    bytes: &[u8],
    workflow: WorkflowId,
    run: RunId,
) -> Result<IndexWorkflowRecord, JournalError> {
    let record = decode::<IndexWorkflowRecord>(bytes, run)?;
    match index_identity::identify(
        record.run_id.get(),
        run.get(),
        u64::from(record.workflow_id.get()),
        u64::from(workflow.get()),
    ) {
        Identity::WrongRun => Err(mismatch(KEYSPACE_INDEX_WORKFLOW, "run_id")),
        Identity::WrongField => Err(mismatch(KEYSPACE_INDEX_WORKFLOW, "workflow_id")),
        Identity::Exact => Ok(record),
    }
}

pub(crate) fn read_action(
    bytes: &[u8],
    action: ActionId,
    run: RunId,
) -> Result<IndexActionRecord, JournalError> {
    let record = decode::<IndexActionRecord>(bytes, run)?;
    match index_identity::identify(
        record.run_id.get(),
        run.get(),
        u64::from(record.action_id.get()),
        u64::from(action.get()),
    ) {
        Identity::WrongRun => Err(mismatch(KEYSPACE_INDEX_ACTION, "run_id")),
        Identity::WrongField => Err(mismatch(KEYSPACE_INDEX_ACTION, "action_id")),
        Identity::Exact => Ok(record),
    }
}
}
#[path = "crates/vb_storage/src/headers.rs"]
mod headers {
fn validate_run_header_read(
    envelope: &RecordEnvelope,
    run: vb_core::RunId,
    record: &RunHeaderRecord,
) -> Result<(), JournalError> {
    use crate::index_identity::{self, Identity};
    match index_identity::identify(record.run.get(), run.get(), envelope.sequence, run.get()) {
        Identity::WrongRun => Err(JournalError::WrongRun {
            expected: run,
            actual: record.run,
        }),
        Identity::WrongField => Err(JournalError::ReplayEnvelopeSequenceMismatch {
            run,
            envelope_seq: envelope.sequence,
            payload_seq: run.get(),
        }),
        Identity::Exact => Ok(()),
    }
}
}
#[path = "crates/vb_storage/src/inputs/mod.rs"]
mod inputs {
impl FjallJournal {
    pub fn run_inputs(&self, run: RunId) -> Result<Option<RunInputsRecord>, JournalError> {
        let key = crate::keys::run_header_key(run)?;
        self.decode_optional_with(
            &self.run_inputs,
            &key,
            MAGIC_INDEX_RECORD,
            MAX_RUN_INPUT_BYTES,
            |_, record: &RunInputsRecord| {
                if crate::index_identity::same_owner(record.run.get(), run.get()) {
                    Ok(())
                } else {
                    Err(JournalError::WrongRun {
                        expected: run,
                        actual: record.run,
                    })
                }
            },
        )
    }
}
}
