use crate::app_impl::prelude::*;
use vb_core::RunId;
use vb_ipc::server::IpcResponse;

#[path = "run_cancel/answer/response.rs"]
mod response;

#[cfg(test)]
mod answer_tests;

const ANSWER_COMMAND: IpcCommand = IpcCommand::AnswerAsk;
const ANSWER_CORRELATION: u64 = 0;

pub(crate) fn cmd_answer(
    run_id: &str,
    selector: crate::args::AnswerSelector,
    value_file: &std::path::Path,
    db: &std::path::Path,
    socket: Option<&std::path::Path>,
    output: OutputFormat,
) -> ExitCode {
    let rid = match run_id.parse::<u64>() {
        Ok(id) => RunId::new(id),
        Err(error) => {
            return response::answer_error(
                &format!("invalid run_id '{run_id}': {error}"),
                output,
                CliExitCode::ValidationFailed,
            );
        }
    };
    let answer_bytes = match crate::file_io::read_file_bounded(
        value_file,
        vb_ipc::MaxPayloadBytes::DEFAULT.get(),
        output,
        CliExitCode::ValidationFailed,
    ) {
        Ok(bytes) => bytes,
        Err(code) => return code,
    };
    let socket_path =
        socket.map_or_else(|| db.with_extension("sock"), std::path::Path::to_path_buf);
    let mut client = match IpcClient::connect(&socket_path) {
        Ok(client) => client,
        Err(error) => {
            return response::answer_error(
                &format!(
                    "error connecting to IPC server at {}: {error}",
                    socket_path.display()
                ),
                output,
                CliExitCode::IpcError,
            );
        }
    };
    let payload = IpcPayload::AnswerAskBound {
        run_id: rid,
        ticket: selector.wire_ticket(),
        boundary_seq: selector.boundary_seq,
        answer: answer_bytes,
        taint: None,
    };

    if let Err(error) = client.send_command(ANSWER_COMMAND, ANSWER_CORRELATION, &payload) {
        return response::answer_error(
            &format!("error sending answer: {error}"),
            output,
            CliExitCode::IpcError,
        );
    }
    match client.recv_response(vb_ipc::MaxPayloadBytes::DEFAULT) {
        Ok((header, reply)) => response::answer_response_with_identity(
            header.command,
            header.correlation,
            reply,
            rid,
            output,
        ),
        Err(error) => response::answer_error(
            &format!("error receiving response: {error}"),
            output,
            CliExitCode::IpcError,
        ),
    }
}

pub(crate) fn cmd_inspect_pending_ask(
    run_id: &str,
    db: &std::path::Path,
    socket: Option<&std::path::Path>,
    output: OutputFormat,
) -> ExitCode {
    let run_id = match parse_run_id(run_id, output) {
        Ok(run_id) => run_id,
        Err(code) => return code,
    };
    let response = (|| {
        let socket_path =
            socket.map_or_else(|| db.with_extension("sock"), std::path::Path::to_path_buf);
        let mut client = IpcClient::connect(&socket_path)?;
        client.send_command(
            IpcCommand::InspectPendingAsk,
            0,
            &IpcPayload::InspectPendingAsk { run_id },
        )?;
        client.recv_response(vb_ipc::MaxPayloadBytes::DEFAULT)
    })();
    match response {
        Ok((
            header,
            IpcResponse::PendingAsk {
                run_id: found,
                ask_step,
                answer_slot,
                boundary_seq,
            },
        )) if header.command == IpcCommand::InspectPendingAsk
            && header.correlation == 0
            && found == run_id.get() =>
        {
            if output == OutputFormat::Text {
                outln!(
                    "run_id={found} ask_step={} answer_slot={} boundary_seq={boundary_seq}",
                    ask_step.get(),
                    answer_slot.get()
                );
            } else {
                emit_json_or_return!(
                    &serde_json::json!({"success": true, "run_id": found,
                        "ask_step": ask_step.get(), "answer_slot": answer_slot.get(),
                        "boundary_seq": boundary_seq}),
                    output,
                );
            }
            ExitCode::SUCCESS
        }
        Ok((header, IpcResponse::NoPendingAsk))
            if header.command == IpcCommand::InspectPendingAsk && header.correlation == 0 =>
        {
            inspect_ask_error(format!("run {} has no pending Ask", run_id.get()), output);
            CliExitCode::ValidationFailed.into()
        }
        Ok((_, other)) => {
            inspect_ask_error(format!("unexpected response: {other:?}"), output);
            CliExitCode::RuntimeFailed.into()
        }
        Err(error) => {
            inspect_ask_error(format!("error inspecting pending Ask: {error}"), output);
            CliExitCode::IpcError.into()
        }
    }
}

fn inspect_ask_error(message: String, output: OutputFormat) {
    if output == OutputFormat::Text {
        errln!("{message}");
    } else {
        json_error(
            &serde_json::json!({"success": false, "error": message}),
            output,
        );
    }
}
