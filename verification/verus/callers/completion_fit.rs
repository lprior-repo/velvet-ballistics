const CALLS: [&str; 1] = ["completion_fit::judge"];

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_003_chunks/chunk_001_preflight_completion.rs"]
mod chunk_001_preflight_completion {

fn encoded_completion_len(
    state: &RunState,
    contract: &ActionContract,
    output: ActionOutputReady,
    actual_len: usize,
) -> RuntimeResult<u32> {
    use crate::shard::helpers::completion_fit::{Fit, Limits, judge};
    let actual = encoded_len_u32(actual_len, contract.max_output_bytes)?;
    let limits = Limits {
        absolute: MAX_ACTION_OUTPUT_BYTES,
        contract: contract.max_output_bytes,
        blob: state.workflow.resource_contract().max_blob_bytes,
    };
    let too_large = |max| Err(RuntimeError::ActionOutputTooLarge { size: actual, max });
    match judge(output.encoded_len, actual, limits) {
        Fit::Fits => Ok(actual),
        Fit::Misreported => Err(RuntimeError::ActionOutputLengthMismatch {
            declared: output.encoded_len,
            actual,
        }),
        Fit::AboveAbsolute => too_large(limits.absolute),
        Fit::AboveContract => too_large(limits.contract),
        Fit::AboveBlob => Err(RuntimeError::ActionOutputBlobTooLarge {
            size: u64::from(actual),
            max: limits.blob,
        }),
    }
}
}
