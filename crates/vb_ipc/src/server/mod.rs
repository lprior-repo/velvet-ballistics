#![forbid(unsafe_code)]
#![allow(unused_imports)]

use vb_core::action::{ActionFailure, ActionFailureCode, ActionTicket};
use vb_core::ids::{ActionId, SeqNo, SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};
use vb_core::workflow::CompiledWorkflow;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::{AskAnswer, AskTicket};
use vb_runtime::trace::TraceEvent;

mod answer_ticket;
mod connection_io;
mod connection_policy;
pub mod dispatch;
pub mod error;
pub mod handlers;
pub mod helpers;
pub mod impl_;
mod listener_policy;
mod poll_policy;
mod reactor;
mod response_io;
pub mod ticket;
pub mod trace;

#[cfg(test)]
mod dispatch_model;

#[cfg(test)]
mod impl_tests;

#[cfg(test)]
mod event_tests;

#[cfg(test)]
mod reactor_tests;

#[cfg(test)]
thread_local! {
    static TEST_NOW: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

fn now() -> std::time::Instant {
    #[cfg(test)]
    if let Some(instant) = TEST_NOW.get() {
        return instant;
    }
    std::time::Instant::now()
}

use crate::{
    IPC_HEADER_LEN, IpcActionOutputPayload, IpcCommand, IpcError, IpcFrameHeader, IpcPayload,
    IpcTraceEvent, IpcTraceEventKind, MaxPayloadBytes, SubmitRunPayload,
};
pub use error::IpcServerError;
use handlers::{
    handle_answer_ask, handle_cancel_run, handle_complete_action, handle_fail_action,
    handle_health, handle_inspect_run, handle_list_events, handle_shutdown, handle_submit_run,
};

pub struct IpcServer {
    socket_path: std::path::PathBuf,
    socket_identity: (u64, u64),
    poll: mio::Poll,
    listener: std::os::unix::net::UnixListener,
    events: mio::Events,
    clients: std::collections::HashMap<usize, ClientConnection>,
    next_token: usize,
    accept_ready: bool,
    accept_deferred: bool,
    shutdown_requested: bool,
    idle_timeout: std::time::Duration,
    rejected_clients: u64,
    displaced_clients: u64,
    last_client_error: Option<IpcServerError>,
    #[cfg(test)]
    test_poll_result: Option<Result<bool, IpcServerError>>,
}

struct ClientConnection {
    stream: mio::net::UnixStream,
    read_buffer: Vec<u8>,
    write_buffer: Vec<u8>,
    magic_state: helpers::MagicValidationState,
    read_ready: bool,
    write_ready: bool,
    close_policy: ClosePolicy,
    last_activity: std::time::Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClosePolicy {
    KeepAlive,
    AfterResponse,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum IpcResponse {
    /// The command is queued for its run. It can still come too late: the shard then drops it,
    /// records `CommandDropped` for the run, and the server prints the reason.
    AcceptedRun {
        run_id: u64,
    },
    Healthy,
    ShuttingDown,
    TraceCount {
        count: u32,
    },
    Events {
        events: Vec<IpcTraceEvent>,
    },
    Inspected {
        run_id: u64,
    },
    BadRequest,
    PayloadError {
        diagnostic: u16,
        message: String,
    },
    CommandPayloadMismatch,
    WorkflowResolutionRequired,
    WorkflowResolutionUnsupported,
    WorkflowDigestMismatch,
    CountOutOfRange {
        actual: usize,
        limit: u32,
    },
    FrameError {
        message: String,
    },
    RuntimeError {
        message: String,
    },
    PendingAsk {
        run_id: u64,
        ask_step: vb_core::StepIdx,
        answer_slot: vb_core::SlotIdx,
        boundary_seq: u64,
    },
    NoPendingAsk,
    SetAside {
        entries: Vec<crate::payloads::SetAsideEntry>,
        waiting: u64,
        total: u64,
        more: bool,
    },
    CommandOutcome {
        outcome: crate::payloads::CommandOutcome,
    },
    EventsWithStats {
        events: Vec<IpcTraceEvent>,
        dropped: u64,
    },
}

pub trait WorkflowResolver {
    fn resolve_workflow(
        &mut self,
        digest: vb_core::WorkflowDigest,
    ) -> Result<CompiledWorkflow, WorkflowResolutionError>;
    fn resolve_action_contracts(
        &mut self,
        _workflow: &CompiledWorkflow,
    ) -> Box<[vb_core::action::ActionContract]> {
        Box::from([])
    }
    fn resolve_capability_grants(
        &mut self,
        _workflow: &CompiledWorkflow,
    ) -> vb_core::CapabilitySet {
        vb_core::CapabilitySet::empty()
    }

    fn prepare_runtime(&mut self, _runtime: &mut Runtime, _workflow: &CompiledWorkflow) {}
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum WorkflowResolutionError {
    #[error("workflow resolution required")]
    Required,
    #[error("workflow not found")]
    NotFound,
    #[error("workflow artifact invalid")]
    InvalidArtifact,
}

pub use helpers::{
    append_read_bytes, borrow_workflow_resolver, extract_payload, frame_error_response,
    frame_total_len, read_buffer_header, send_response,
};

#[cfg(test)]
impl IpcServer {
    pub(crate) fn client_count(&self) -> usize {
        self.clients.len()
    }

    pub(crate) fn client_stream_mut(
        &mut self,
        token_index: usize,
    ) -> Option<&mut mio::net::UnixStream> {
        self.clients.get_mut(&token_index).map(|c| &mut c.stream)
    }

    pub(crate) fn client_write_buffer_mut(&mut self, token_index: usize) -> Option<&mut Vec<u8>> {
        self.clients
            .get_mut(&token_index)
            .map(|c| &mut c.write_buffer)
    }

    pub(crate) fn set_test_poll_once_result(&mut self, result: Result<bool, IpcServerError>) {
        self.test_poll_result = Some(result);
    }

    pub(crate) fn reregister_client(
        &mut self,
        token_index: usize,
        interest: mio::Interest,
    ) -> Result<(), IpcServerError> {
        let token = mio::Token(token_index);
        let client =
            self.clients
                .get_mut(&token_index)
                .ok_or_else(|| IpcServerError::PollFailed {
                    source: std::io::Error::new(std::io::ErrorKind::NotFound, "client not found"),
                })?;
        self.poll
            .registry()
            .reregister(&mut client.stream, token, interest)
            .map_err(|source| IpcServerError::PollFailed { source })
    }
}
