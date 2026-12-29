use super::{Retry, RunCheckpointV1, RunId};
use crate::app_impl::prelude::*;
use vb_storage::JournalEvent;

impl Retry<'_> {
    pub(super) fn checkpoint(
        &self,
        events: &[JournalEvent],
        step: u16,
    ) -> Result<RunCheckpointV1, ExitCode> {
        load_latest_retry_checkpoint(events, self.run, step).map_err(|message| {
            if self.output == OutputFormat::Text {
                errln!("{message}");
            } else {
                json_error(
                    &serde_json::json!({
                        "success": false,
                        "error": message,
                        "observed_failed_step": step,
                        "requested_step": step
                    }),
                    self.output,
                );
            }
            CliExitCode::LifecycleError.into()
        })
    }
}

const MISSING_CHECKPOINT: &str =
    "run has no durable retry checkpoint for this failure; use retry --from-start";

fn load_latest_retry_checkpoint(
    events: &[JournalEvent],
    run: RunId,
    requested_step: u16,
) -> Result<RunCheckpointV1, String> {
    // An older attempt's checkpoint cannot authorize a later failure.
    let Some(JournalEvent::RetryCheckpoint {
        run: checkpoint_run,
        step,
        payload_digest,
        payload,
        ..
    }) = events.last()
    else {
        return Err(MISSING_CHECKPOINT.to_string());
    };
    check_identity(
        *checkpoint_run,
        step.get(),
        run,
        requested_step,
        "retry checkpoint",
    )?;
    decode(payload, payload_digest, run, requested_step)
}

fn check_identity(
    observed_run: RunId,
    observed_step: u16,
    run: RunId,
    requested_step: u16,
    label: &str,
) -> Result<(), String> {
    if observed_run != run {
        return Err(format!(
            "{label} belongs to run {}, expected {}",
            observed_run.get(),
            run.get()
        ));
    }
    if observed_step != requested_step {
        return Err(format!(
            "{label} step {observed_step} does not match requested step {requested_step}"
        ));
    }
    Ok(())
}

fn decode(
    payload: &[u8],
    digest: &[u8; 32],
    run: RunId,
    step: u16,
) -> Result<RunCheckpointV1, String> {
    if blake3::hash(payload).as_bytes() != digest {
        return Err("retry checkpoint payload digest mismatch".to_string());
    }
    let checkpoint: RunCheckpointV1 = postcard::from_bytes(payload)
        .map_err(|e| format!("retry checkpoint decode failed: {e}"))?;
    check_identity(
        checkpoint.run_id,
        checkpoint.retry_step.get(),
        run,
        step,
        "retry checkpoint payload",
    )?;
    Ok(checkpoint)
}
