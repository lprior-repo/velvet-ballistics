const CALLS: [&str; 1] = ["submit_policy::accepts"];

#[path = "crates/vb_ipc/src/server/handlers/runs.rs"]
mod runs {
pub fn handle_submit_run(
    header: &crate::IpcFrameHeader,
    payload: &[u8],
    runtime: &mut Runtime,
    resolver: Option<&mut dyn WorkflowResolver>,
) -> IpcResponse {
    decode_submit(header.command, payload).map_or_else(
        |response| response,
        |submit| submit_resolved_workflow(header.command, submit, runtime, resolver),
    )
}
pub(crate) fn handle_socket_submit(
    command: IpcCommand,
    payload: &[u8],
    runtime: &mut Runtime,
    resolver: Option<&mut dyn WorkflowResolver>,
) -> Result<IpcResponse, IpcServerError> {
    let submit = match decode_submit(command, payload) {
        Ok(submit) => submit,
        Err(response) => return Ok(response),
    };
    let run = submit.run_id;
    let response = admit_submission(submit, runtime, resolver)?;
    if matches!(response, IpcResponse::AcceptedRun { .. }) {
        runtime
            .persist_admitted_run(run)
            .map_err(|source| IpcServerError::SubmissionFailed { source })?;
    }
    Ok(response)
}
fn admit_submission(
    submit: SubmitRunPayload,
    runtime: &mut Runtime,
    resolver: Option<&mut dyn WorkflowResolver>,
) -> Result<IpcResponse, IpcServerError> {
    if submit.run_id.get() == 0 {
        return Ok(IpcResponse::BadRequest);
    }
    if let Some(response) = submit_input_error(&submit) {
        return Ok(response);
    }
    let Some(resolver) = resolver else {
        return Ok(IpcResponse::WorkflowResolutionRequired);
    };
    let resolved = match resolve_submission(&submit, resolver) {
        Ok(resolved) => resolved,
        Err(response) => return Ok(response),
    };
    resolver.prepare_runtime(runtime, &resolved.workflow);
    let run = submit.run_id;
    match runtime.admit_compiled_submission(
        run,
        resolved.workflow,
        &resolved.inputs,
        resolved.grants,
        &resolved.contracts,
    ) {
        Ok(()) => Ok(IpcResponse::AcceptedRun { run_id: run.get() }),
        Err(error) => submission_error(error),
    }
}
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

#[path = "crates/vb_ipc/src/server/dispatch.rs"]
mod dispatch {
pub fn dispatch_external_command(
    header: &crate::IpcFrameHeader,
    payload: &[u8],
    runtime: &mut Runtime,
    resolver: Option<&mut dyn WorkflowResolver>,
) -> Result<IpcResponse, IpcServerError> {
    match header.command {
        command @ (IpcCommand::SubmitRun | IpcCommand::SubmitRunInline) => {
            handle_socket_submit(command, payload, runtime, resolver)
        }
        _ => Ok(dispatch_command_with_resolver(
            header, payload, runtime, resolver,
        )),
    }
}
pub fn dispatch_command_with_resolver(
    header: &crate::IpcFrameHeader,
    payload: &[u8],
    runtime: &mut Runtime,
    resolver: Option<&mut dyn WorkflowResolver>,
) -> IpcResponse {
    if matches!(
        header.command,
        IpcCommand::CancelRun
            | IpcCommand::CompleteAction
            | IpcCommand::FailAction
            | IpcCommand::AnswerAsk
            | IpcCommand::SubmitBoundGateDecision
    ) {
        let reply = runtime.with_delivery_ticket(header.correlation, |rt| {
            dispatch_payload(header, payload, rt, resolver)
        });
        if let IpcResponse::AcceptedRun { run_id } = &reply {
            runtime.record_acceptance(
                vb_core::RunId::new(*run_id),
                header.correlation,
                header.command == IpcCommand::CancelRun,
            );
        }
        return reply;
    }
    dispatch_payload(header, payload, runtime, resolver)
}

fn dispatch_payload(
    header: &crate::IpcFrameHeader,
    payload: &[u8],
    runtime: &mut Runtime,
    resolver: Option<&mut dyn WorkflowResolver>,
) -> IpcResponse {
    match header.command {
        IpcCommand::Health => handle_health(),
        IpcCommand::Shutdown => handle_shutdown(runtime),
        IpcCommand::SubmitRun => handle_submit_run(header, payload, runtime, resolver),
        IpcCommand::SubmitRunInline => handle_submit_run_inline(payload, runtime, resolver),
        IpcCommand::CancelRun => handle_cancel_run(payload, runtime),
        IpcCommand::InspectRun => handle_inspect_run(payload, runtime),
        IpcCommand::InspectPendingAsk => handle_inspect_pending_ask(payload, runtime),
        IpcCommand::ListEvents => handle_list_events(payload, runtime),
        IpcCommand::ListSetAside => handle_list_set_aside(payload, runtime),
        IpcCommand::CommandOutcome => handle_command_outcome(payload, runtime),
        IpcCommand::ListEventsWithStats => handle_list_events_with_stats(payload, runtime),
        IpcCommand::AnswerAsk => handle_answer_ask(payload, runtime),
        IpcCommand::CompleteAction => handle_complete_action(payload, runtime),
        IpcCommand::FailAction => handle_fail_action(payload, runtime),
        IpcCommand::DrainTrace => handle_drain_trace(payload, runtime),
        IpcCommand::SubmitBoundGateDecision => handle_submit_bound_gate_decision(payload, runtime),
        IpcCommand::UnknownCommand(_) => IpcResponse::BadRequest,
    }
}
}
