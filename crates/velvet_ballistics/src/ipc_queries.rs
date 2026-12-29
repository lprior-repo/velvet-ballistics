#![forbid(unsafe_code)]

use crate::app_impl::prelude::*;
use vb_core::RunId;
use vb_ipc::server::IpcResponse;

fn query_error(message: String, output: OutputFormat, code: CliExitCode) -> ExitCode {
    if output == OutputFormat::Text {
        errln!("{message}");
    } else {
        json_error(
            &serde_json::json!({"success": false, "error": message}),
            output,
        );
    }
    code.into()
}

fn rid(raw: &str, output: OutputFormat) -> Result<RunId, ExitCode> {
    parse_run_id(raw, output)
}

fn client_error(error: impl std::fmt::Display, output: OutputFormat) -> ExitCode {
    query_error(
        format!("IPC query failed: {error}"),
        output,
        CliExitCode::IpcError,
    )
}

pub(crate) fn cmd_list_set_aside(
    from_run: &str,
    limit: u32,
    db: &std::path::Path,
    output: OutputFormat,
) -> ExitCode {
    let from_run = match rid(from_run, output) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let response = (|| {
        let mut client = IpcClient::connect(&db.with_extension("sock"))?;
        client.send_command(
            IpcCommand::ListSetAside,
            0,
            &IpcPayload::ListSetAside { from_run, limit },
        )?;
        client.recv_query_response(IpcCommand::ListSetAside, 0)
    })();
    match response {
        Ok((
            header,
            IpcResponse::SetAside {
                entries,
                waiting,
                total,
                more,
            },
        )) if header.command == IpcCommand::ListSetAside && header.correlation == 0 => {
            if output == OutputFormat::Text {
                for entry in &entries {
                    outln!("run_id={} reason={}", entry.run_id.get(), entry.reason);
                }
                outln!("waiting={waiting} total={total} more={more}");
            } else {
                emit_json_or_return!(
                    &serde_json::json!({"success": true, "entries": entries, "waiting": waiting, "total": total, "more": more}),
                    output
                );
            }
            ExitCode::SUCCESS
        }
        Ok((_, other)) => query_error(
            format!("unexpected response: {other:?}"),
            output,
            CliExitCode::RuntimeFailed,
        ),
        Err(error) => client_error(error, output),
    }
}

pub(crate) fn cmd_command_outcome(
    run_id: &str,
    ticket: u64,
    db: &std::path::Path,
    output: OutputFormat,
) -> ExitCode {
    let run_id = match rid(run_id, output) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let response = (|| {
        let mut client = IpcClient::connect(&db.with_extension("sock"))?;
        client.send_command(
            IpcCommand::CommandOutcome,
            0,
            &IpcPayload::CommandOutcome { run_id, ticket },
        )?;
        client.recv_query_response(IpcCommand::CommandOutcome, 0)
    })();
    match response {
        Ok((header, IpcResponse::CommandOutcome { outcome }))
            if header.command == IpcCommand::CommandOutcome && header.correlation == 0 =>
        {
            if output == OutputFormat::Text {
                outln!("{outcome:?}");
            } else {
                emit_json_or_return!(
                    &serde_json::json!({"success": true, "outcome": outcome}),
                    output
                );
            }
            ExitCode::SUCCESS
        }
        Ok((_, other)) => query_error(
            format!("unexpected response: {other:?}"),
            output,
            CliExitCode::RuntimeFailed,
        ),
        Err(error) => client_error(error, output),
    }
}

pub(crate) fn cmd_events_with_stats(
    run_id: &str,
    from_sequence: u64,
    db: &std::path::Path,
    output: OutputFormat,
) -> ExitCode {
    let run_id = match rid(run_id, output) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let response = (|| {
        let mut client = IpcClient::connect(&db.with_extension("sock"))?;
        client.send_command(
            IpcCommand::ListEventsWithStats,
            0,
            &IpcPayload::ListEventsWithStats {
                run_id,
                from_sequence,
            },
        )?;
        client.recv_query_response(IpcCommand::ListEventsWithStats, 0)
    })();
    match response {
        Ok((header, IpcResponse::EventsWithStats { events, dropped }))
            if header.command == IpcCommand::ListEventsWithStats && header.correlation == 0 =>
        {
            if output == OutputFormat::Text {
                for event in &events {
                    outln!("{} {:?}", event.sequence, event.kind);
                }
                outln!("dropped={dropped}");
            } else {
                emit_json_or_return!(
                    &serde_json::json!({"success": true, "events": events, "dropped": dropped}),
                    output
                );
            }
            ExitCode::SUCCESS
        }
        Ok((_, other)) => query_error(
            format!("unexpected response: {other:?}"),
            output,
            CliExitCode::RuntimeFailed,
        ),
        Err(error) => client_error(error, output),
    }
}
