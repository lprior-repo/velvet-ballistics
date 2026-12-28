#![forbid(unsafe_code)]
use super::connection_policy;
use super::dispatch::dispatch_external_command;
use super::helpers::{MagicValidationState, validate_magic_early};
use super::{
    ClientConnection, ClosePolicy, IpcResponse, IpcServer, IpcServerError, WorkflowResolver,
};
use crate::frame_size;
use crate::{IPC_HEADER_LEN, IpcCommand, IpcError, IpcFrameHeader, MaxPayloadBytes};
use mio::{Interest, Token};
use std::io::{Read, Write};
use std::ops::ControlFlow;
use vb_runtime::runtime::Runtime;

const IO_OPERATIONS_PER_TURN: usize = 64;

#[cfg(test)]
#[path = "connection_io_write_tests.rs"]
mod write_tests;

enum ReadProgress {
    Incomplete,
    Closed,
    Request(IpcFrameHeader),
}

pub(super) enum WriteResult {
    Closed,
    Wrote,
    WouldBlock,
    Interrupted,
}

struct ReadyRequest {
    token: usize,
    header: IpcFrameHeader,
}

impl IpcServer {
    pub(crate) fn handle_readable(
        &mut self,
        token: usize,
        runtime: &mut Runtime,
        resolver: Option<&mut dyn WorkflowResolver>,
    ) -> Result<bool, IpcServerError> {
        match self.read_client_request(token) {
            Ok(ReadProgress::Closed) => Ok(true),
            Ok(ReadProgress::Incomplete) => Ok(false),
            Ok(ReadProgress::Request(header)) => {
                self.dispatch_request(ReadyRequest { token, header }, runtime, resolver)
            }
            Err(IpcServerError::FrameInvalid { source }) => self.reject_frame(token, source),
            Err(error) => Err(error),
        }
    }

    fn read_client_request(&mut self, token: usize) -> Result<ReadProgress, IpcServerError> {
        let Some(client) = self.clients.get_mut(&token) else {
            return Ok(ReadProgress::Closed);
        };
        if !client.write_buffer.is_empty() {
            return Ok(ReadProgress::Incomplete);
        }
        read_request(client)
    }

    fn dispatch_request(
        &mut self,
        request: ReadyRequest,
        runtime: &mut Runtime,
        resolver: Option<&mut dyn WorkflowResolver>,
    ) -> Result<bool, IpcServerError> {
        let Some(client) = self.clients.get_mut(&request.token) else {
            return Ok(true);
        };
        let payload = super::extract_payload(
            &mut client.read_buffer,
            super::frame_total_len(&request.header)?,
        )?;
        let response = dispatch_external_command(&request.header, &payload, runtime, resolver)?;
        let close = queue_response(
            client,
            self.poll.registry(),
            request.token,
            &request.header,
            &response,
        )?;
        self.shutdown_requested |= matches!(response, IpcResponse::ShuttingDown);
        Ok(close)
    }

    fn reject_frame(&mut self, token: usize, source: IpcError) -> Result<bool, IpcServerError> {
        if matches!(source, IpcError::InvalidMagic { .. }) {
            return Ok(true);
        }
        let Some(client) = self.clients.get_mut(&token) else {
            return Ok(true);
        };
        client.close_policy = ClosePolicy::AfterResponse;
        let header = refused_request(&client.read_buffer);
        queue_response(
            client,
            self.poll.registry(),
            token,
            &header,
            &super::frame_error_response(source),
        )
    }

    pub(crate) fn handle_writable(&mut self, token: usize) -> Result<bool, IpcServerError> {
        let Some(client) = self.clients.get_mut(&token) else {
            return Ok(true);
        };
        for _ in 0..IO_OPERATIONS_PER_TURN {
            if let ControlFlow::Break(close) =
                writable_step(client, self.poll.registry(), token, write_pending_chunk)?
            {
                return Ok(close);
            }
        }
        client.write_ready = true;
        Ok(false)
    }
}

pub(super) fn writable_step(
    client: &mut ClientConnection,
    registry: &mio::Registry,
    token: usize,
    write: impl FnOnce(&mut ClientConnection) -> Result<WriteResult, IpcServerError>,
) -> Result<ControlFlow<bool>, IpcServerError> {
    if client.write_buffer.is_empty() {
        return finish_response(client, registry, token).map(ControlFlow::Break);
    }
    match write(client)? {
        WriteResult::Closed => Ok(ControlFlow::Break(true)),
        WriteResult::WouldBlock => Ok(ControlFlow::Break(false)),
        WriteResult::Wrote => {
            if client.write_buffer.is_empty() {
                client.last_activity = super::now();
            }
            Ok(ControlFlow::Continue(()))
        }
        WriteResult::Interrupted => Ok(ControlFlow::Continue(())),
    }
}

fn write_pending_chunk(client: &mut ClientConnection) -> Result<WriteResult, IpcServerError> {
    write_pending_bytes(
        &mut client.stream,
        &mut client.write_buffer,
        &mut client.write_ready,
    )
}

pub(super) fn write_pending_bytes(
    writer: &mut impl Write,
    pending: &mut Vec<u8>,
    ready: &mut bool,
) -> Result<WriteResult, IpcServerError> {
    match writer.write(pending) {
        Ok(0) => Ok(WriteResult::Closed),
        Ok(count) => {
            pending.drain(..count).for_each(|_| ());
            Ok(WriteResult::Wrote)
        }
        Err(source) if source.kind() == std::io::ErrorKind::WouldBlock => {
            *ready = false;
            Ok(WriteResult::WouldBlock)
        }
        Err(source) if source.kind() == std::io::ErrorKind::Interrupted => {
            Ok(WriteResult::Interrupted)
        }
        Err(source) => Err(IpcServerError::ResponseWriteFailed { source }),
    }
}

fn read_request(client: &mut ClientConnection) -> Result<ReadProgress, IpcServerError> {
    for _ in 0..IO_OPERATIONS_PER_TURN {
        let remaining = request_remaining(client)?;
        if remaining == 0 {
            return completed_request(client);
        }
        if let Some(progress) = read_request_chunk(client, remaining)? {
            return Ok(progress);
        }
    }
    client.read_ready = true;
    Ok(ReadProgress::Incomplete)
}

fn completed_request(client: &ClientConnection) -> Result<ReadProgress, IpcServerError> {
    let bytes = super::read_buffer_header(&client.read_buffer)?;
    IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT)
        .map(ReadProgress::Request)
        .map_err(|source| IpcServerError::FrameInvalid { source })
}

fn read_request_chunk(
    client: &mut ClientConnection,
    remaining: usize,
) -> Result<Option<ReadProgress>, IpcServerError> {
    let mut scratch = [0; 4096];
    let writable = scratch
        .get_mut(..remaining.min(4096))
        .ok_or(IpcServerError::ReadBufferTooLarge)?;
    match client.stream.read(writable) {
        Ok(0) => Ok(Some(ReadProgress::Closed)),
        Ok(count) => {
            if connection_policy::starts_clock(client.read_buffer.len()) {
                client.last_activity = super::now();
            }
            super::append_read_bytes(&mut client.read_buffer, &scratch, count)?;
            Ok(None)
        }
        Err(source) if source.kind() == std::io::ErrorKind::WouldBlock => {
            client.read_ready = false;
            Ok(Some(ReadProgress::Incomplete))
        }
        Err(source) if source.kind() == std::io::ErrorKind::Interrupted => Ok(None),
        Err(source) => Err(IpcServerError::RequestReadFailed { source }),
    }
}

/// The header a refused frame is answered with. It carries the command and the
/// correlation of the frame when both can be read, so that a client with several
/// requests under way knows which one failed.
fn refused_request(frame: &[u8]) -> IpcFrameHeader {
    let unnamed = IpcFrameHeader::new(IpcCommand::Health, 0, 0, 0);
    let Ok(bytes) = super::read_buffer_header(frame) else {
        return unnamed;
    };
    IpcFrameHeader::decode(&without_refusable_fields(bytes), MaxPayloadBytes::DEFAULT)
        .unwrap_or(unnamed)
}

fn without_refusable_fields(mut header: [u8; IPC_HEADER_LEN]) -> [u8; IPC_HEADER_LEN] {
    const FLAGS_AND_RESERVED: std::ops::Range<usize> = 8..12;
    const PAYLOAD_LENGTH: std::ops::Range<usize> = 20..24;
    for field in [FLAGS_AND_RESERVED, PAYLOAD_LENGTH] {
        if let Some(bytes) = header.get_mut(field) {
            bytes.fill(0);
        }
    }
    header
}

fn request_remaining(client: &mut ClientConnection) -> Result<usize, IpcServerError> {
    let length = client.read_buffer.len();
    if length < 4 {
        return Ok(frame_size::missing(length, 4));
    }
    client.magic_state = validate_magic_early(&client.read_buffer)
        .map_err(|source| IpcServerError::FrameInvalid { source })?;
    if length < IPC_HEADER_LEN {
        return Ok(frame_size::missing(length, IPC_HEADER_LEN));
    }
    let bytes = super::read_buffer_header(&client.read_buffer)?;
    let header = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT)
        .map_err(|source| IpcServerError::FrameInvalid { source })?;
    let total = super::frame_total_len(&header)?;
    Ok(frame_size::missing(length, total))
}

fn queue_response(
    client: &mut ClientConnection,
    registry: &mio::Registry,
    token: usize,
    header: &IpcFrameHeader,
    response: &IpcResponse,
) -> Result<bool, IpcServerError> {
    super::send_response(
        &mut client.stream,
        &mut client.write_buffer,
        registry,
        Token(token),
        header,
        response,
    )?;
    client.last_activity = super::now();
    client.magic_state = MagicValidationState::AwaitingMagic;
    client.read_ready = true;
    client.write_ready = !client.write_buffer.is_empty();
    Ok(client.close_policy == ClosePolicy::AfterResponse && client.write_buffer.is_empty())
}

fn finish_response(
    client: &mut ClientConnection,
    registry: &mio::Registry,
    token: usize,
) -> Result<bool, IpcServerError> {
    client.write_ready = false;
    if client.close_policy == ClosePolicy::AfterResponse {
        return Ok(true);
    }
    registry
        .reregister(&mut client.stream, Token(token), Interest::READABLE)
        .map_err(|source| IpcServerError::PollFailed { source })?;
    client.read_ready = true;
    Ok(false)
}
