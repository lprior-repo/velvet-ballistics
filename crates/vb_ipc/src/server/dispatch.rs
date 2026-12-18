#![forbid(unsafe_code)]

use vb_runtime::runtime::Runtime;

use super::error::IpcServerError;
use crate::server::{IpcServer, WorkflowResolver};

pub fn serve_ipc(
    server: &mut IpcServer,
    runtime: &mut Runtime,
    timeout: Option<std::time::Duration>,
) -> Result<bool, IpcServerError> {
    server.poll_once(runtime, timeout)
}

pub fn serve_ipc_with_resolver(
    server: &mut IpcServer,
    runtime: &mut Runtime,
    timeout: Option<std::time::Duration>,
    resolver: Option<&mut dyn WorkflowResolver>,
) -> Result<bool, IpcServerError> {
    server.poll_once_with_resolver(runtime, timeout, resolver)
}

use super::handlers::runs::handle_socket_submit;
use super::handlers::{
    handle_answer_ask, handle_cancel_run, handle_complete_action, handle_fail_action,
    handle_health, handle_inspect_pending_ask, handle_inspect_run, handle_list_events,
    handle_shutdown, handle_submit_bound_gate_decision, handle_submit_run,
    handle_submit_run_inline,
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
    match header.command {
        IpcCommand::Health => handle_health(),
        IpcCommand::Shutdown => handle_shutdown(runtime),
        IpcCommand::SubmitRun => handle_submit_run(header, payload, runtime, resolver),
        IpcCommand::SubmitRunInline => handle_submit_run_inline(payload, runtime, resolver),
        IpcCommand::CancelRun => handle_cancel_run(payload, runtime),
        IpcCommand::InspectRun => handle_inspect_run(payload, runtime),
        IpcCommand::InspectPendingAsk => handle_inspect_pending_ask(payload, runtime),
        IpcCommand::ListEvents => handle_list_events(payload, runtime),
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
    use crate::tests::temp_socket_path;
    use std::num::NonZeroUsize;
    use std::time::Duration;
    use vb_runtime::runtime::Runtime;
    use vb_runtime::shard::ShardConfig;

    struct CleanupPath<'a>(&'a std::path::Path);
    impl Drop for CleanupPath<'_> {
        fn drop(&mut self) {
            if let Err(_cleanup_error) = std::fs::remove_file(self.0) {}
        }
    }

    fn make_runtime() -> Result<Runtime, vb_runtime::RuntimeError> {
        let config = ShardConfig {
            policy: vb_core::policy::RuntimePolicy::Relaxed,
            ..ShardConfig::default()
        };
        Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)
    }

    #[test]
    fn serve_ipc_returns_true_when_server_should_continue() -> proptest::test_runner::TestCaseResult
    {
        let path = temp_socket_path("continue");
        let _cleanup = CleanupPath(&path);
        let mut server = IpcServer::bind(&path)?;
        let mut runtime = make_runtime()?;
        server.set_test_poll_once_result(Ok(true));
        let result = serve_ipc(&mut server, &mut runtime, Some(Duration::ZERO));
        proptest::prop_assert_eq!(result, Ok(true));
        Ok(())
    }

    #[test]
    fn serve_ipc_returns_false_on_shutdown() -> proptest::test_runner::TestCaseResult {
        let path = temp_socket_path("shutdown");
        let _cleanup = CleanupPath(&path);
        let mut server = IpcServer::bind(&path)?;
        let mut runtime = make_runtime()?;
        server.set_test_poll_once_result(Ok(false));
        let result = serve_ipc(&mut server, &mut runtime, Some(Duration::ZERO));
        proptest::prop_assert_eq!(result, Ok(false));
        Ok(())
    }

    #[test]
    fn serve_ipc_propagates_poll_once_errors() -> proptest::test_runner::TestCaseResult {
        let path = temp_socket_path("error");
        let _cleanup = CleanupPath(&path);
        let mut server = IpcServer::bind(&path)?;
        let mut runtime = make_runtime()?;
        server.set_test_poll_once_result(Err(IpcServerError::TooManyClients));
        let result = serve_ipc(&mut server, &mut runtime, Some(Duration::ZERO));
        proptest::prop_assert!(matches!(result, Err(IpcServerError::TooManyClients)));
        Ok(())
    }

    #[test]
    fn serve_ipc_with_resolver_forwards_to_poll_once_with_resolver()
    -> proptest::test_runner::TestCaseResult {
        let path = temp_socket_path("resolver");
        let _cleanup = CleanupPath(&path);
        let mut server = IpcServer::bind(&path)?;
        let mut runtime = make_runtime()?;
        server.set_test_poll_once_result(Ok(true));
        let result = serve_ipc_with_resolver(&mut server, &mut runtime, Some(Duration::ZERO), None);
        proptest::prop_assert_eq!(result, Ok(true));
        Ok(())
    }

    #[test]
    fn serve_ipc_with_resolver_returns_false_when_server_should_shutdown()
    -> proptest::test_runner::TestCaseResult {
        let path = temp_socket_path("resolver_shutdown");
        let _cleanup = CleanupPath(&path);
        let mut server = IpcServer::bind(&path)?;
        let mut runtime = make_runtime()?;
        server.set_test_poll_once_result(Ok(false));
        let result = serve_ipc_with_resolver(&mut server, &mut runtime, Some(Duration::ZERO), None);
        proptest::prop_assert_eq!(result, Ok(false));
        Ok(())
    }

    #[test]
    fn serve_ipc_with_resolver_propagates_poll_once_errors() -> proptest::test_runner::TestCaseResult
    {
        let path = temp_socket_path("resolver_error");
        let _cleanup = CleanupPath(&path);
        let mut server = IpcServer::bind(&path)?;
        let mut runtime = make_runtime()?;
        server.set_test_poll_once_result(Err(IpcServerError::TooManyClients));
        let result = serve_ipc_with_resolver(&mut server, &mut runtime, Some(Duration::ZERO), None);
        proptest::prop_assert!(matches!(result, Err(IpcServerError::TooManyClients)));
        Ok(())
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
