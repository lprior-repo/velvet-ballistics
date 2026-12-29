#![forbid(unsafe_code)]

use vb_runtime::runtime::Runtime;

use super::error::IpcServerError;
use crate::server::WorkflowResolver;

use super::handlers::runs::handle_socket_submit;
use super::handlers::{
    handle_answer_ask, handle_cancel_run, handle_command_outcome, handle_complete_action,
    handle_fail_action, handle_health, handle_inspect_pending_ask, handle_inspect_run,
    handle_list_events, handle_list_events_with_stats, handle_list_set_aside, handle_shutdown,
    handle_submit_bound_gate_decision, handle_submit_run, handle_submit_run_inline,
};
use super::trace::handle_drain_trace;
use crate::IpcCommand;
use crate::server::IpcResponse;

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

#[cfg(test)]
pub fn dispatch_command(
    header: &crate::IpcFrameHeader,
    payload: &[u8],
    runtime: &mut Runtime,
) -> IpcResponse {
    dispatch_command_with_resolver(header, payload, runtime, None)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroUsize;
    use vb_runtime::runtime::Runtime;
    use vb_runtime::shard::ShardConfig;

    fn make_runtime() -> Result<Runtime, vb_runtime::RuntimeError> {
        let config = ShardConfig {
            policy: vb_core::policy::RuntimePolicy::Relaxed,
            ..ShardConfig::default()
        };
        Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)
    }

    #[test]
    fn dispatch_command_wrapper_delegates_to_dispatch_command_with_resolver()
    -> proptest::test_runner::TestCaseResult {
        let mut runtime = make_runtime()?;
        let header = crate::IpcFrameHeader::new(IpcCommand::Health, 0, 0, 0);
        let response = dispatch_command(&header, &[], &mut runtime);
        proptest::prop_assert_eq!(response, IpcResponse::Healthy);
        Ok(())
    }

    #[test]
    fn dispatch_command_with_resolver_submit_run_inline() -> proptest::test_runner::TestCaseResult {
        let mut runtime = make_runtime()?;
        let header = crate::IpcFrameHeader::new(IpcCommand::SubmitRunInline, 0, 0, 0);
        let response = dispatch_command_with_resolver(&header, &[], &mut runtime, None);
        match response {
            IpcResponse::PayloadError { .. } | IpcResponse::BadRequest => {}
            other => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "expected PayloadError or BadRequest, got {other:?}"
                )));
            }
        }
        Ok(())
    }

    #[test]
    fn dispatch_command_with_resolver_cancel_run() -> proptest::test_runner::TestCaseResult {
        let mut runtime = make_runtime()?;
        let header = crate::IpcFrameHeader::new(IpcCommand::CancelRun, 0, 0, 0);
        let response = dispatch_command_with_resolver(&header, &[], &mut runtime, None);
        proptest::prop_assert_eq!(response, IpcResponse::BadRequest);
        Ok(())
    }

    #[test]
    fn dispatch_command_with_resolver_inspect_run() -> proptest::test_runner::TestCaseResult {
        let mut runtime = make_runtime()?;
        let header = crate::IpcFrameHeader::new(IpcCommand::InspectRun, 0, 0, 0);
        let response = dispatch_command_with_resolver(&header, &[], &mut runtime, None);
        proptest::prop_assert_eq!(response, IpcResponse::BadRequest);
        Ok(())
    }

    #[test]
    fn dispatch_command_with_resolver_list_events() -> proptest::test_runner::TestCaseResult {
        let mut runtime = make_runtime()?;
        let header = crate::IpcFrameHeader::new(IpcCommand::ListEvents, 0, 0, 0);
        let response = dispatch_command_with_resolver(&header, &[], &mut runtime, None);
        proptest::prop_assert_eq!(response, IpcResponse::BadRequest);
        Ok(())
    }

    #[test]
    fn dispatch_command_with_resolver_answer_ask() -> proptest::test_runner::TestCaseResult {
        let mut runtime = make_runtime()?;
        let header = crate::IpcFrameHeader::new(IpcCommand::AnswerAsk, 0, 0, 0);
        let response = dispatch_command_with_resolver(&header, &[], &mut runtime, None);
        proptest::prop_assert_eq!(response, IpcResponse::BadRequest);
        Ok(())
    }

    #[test]
    fn dispatch_command_with_resolver_complete_action() -> proptest::test_runner::TestCaseResult {
        let mut runtime = make_runtime()?;
        let header = crate::IpcFrameHeader::new(IpcCommand::CompleteAction, 0, 0, 0);
        let response = dispatch_command_with_resolver(&header, &[], &mut runtime, None);
        proptest::prop_assert_eq!(response, IpcResponse::BadRequest);
        Ok(())
    }

    #[test]
    fn dispatch_command_with_resolver_fail_action() -> proptest::test_runner::TestCaseResult {
        let mut runtime = make_runtime()?;
        let header = crate::IpcFrameHeader::new(IpcCommand::FailAction, 0, 0, 0);
        let response = dispatch_command_with_resolver(&header, &[], &mut runtime, None);
        proptest::prop_assert_eq!(response, IpcResponse::BadRequest);
        Ok(())
    }

    #[test]
    fn dispatch_command_with_resolver_drain_trace() -> proptest::test_runner::TestCaseResult {
        let mut runtime = make_runtime()?;
        let header = crate::IpcFrameHeader::new(IpcCommand::DrainTrace, 0, 0, 0);
        let response = dispatch_command_with_resolver(&header, &[], &mut runtime, None);
        proptest::prop_assert_eq!(response, IpcResponse::BadRequest);
        Ok(())
    }
}
