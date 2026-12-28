const CALLS: [&str; 1] = ["submit_policy::accepts"];

#[path = "crates/vb_ipc/src/server/handlers/runs.rs"]
mod runs {
fn submit_kind(command: IpcCommand) -> Kind {
    match command {
        IpcCommand::SubmitRun => Kind::Named,
        IpcCommand::SubmitRunInline => Kind::Inline,
        _ => Kind::Other,
    }
}
fn decode_submit(command: IpcCommand, payload: &[u8]) -> Result<SubmitRunPayload, IpcResponse> {
    let (kind, submit) = match decode_payload::<crate::IpcPayload>(payload)? {
        crate::IpcPayload::SubmitRun(submit) => (Kind::Named, submit),
        crate::IpcPayload::SubmitRunInline(submit) => (Kind::Inline, submit),
        _ => return Err(IpcResponse::CommandPayloadMismatch),
    };
    if submit_policy::accepts(submit_kind(command), Some(kind)) {
        Ok(submit)
    } else {
        Err(IpcResponse::CommandPayloadMismatch)
    }
}
pub fn submit_resolved_workflow(
    command: IpcCommand,
    submit: SubmitRunPayload,
    runtime: &mut Runtime,
    resolver: Option<&mut dyn WorkflowResolver>,
) -> IpcResponse {
    if !submit_policy::accepts(submit_kind(command), None) {
        return IpcResponse::CommandPayloadMismatch;
    }
    admit_submission(submit, runtime, resolver).unwrap_or_else(|error| IpcResponse::RuntimeError {
        message: sanitize_runtime_error(&error),
    })
}
}
