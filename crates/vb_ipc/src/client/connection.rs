#![forbid(unsafe_code)]

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use super::error::IpcClientError;
use crate::frame::{read_frame_header_bounded, read_frame_payload_bounded};
use crate::server::IpcResponse;
use crate::{IpcCommand, IpcError, IpcPayload, MaxPayloadBytes};

pub struct IpcClient {
    pub(crate) stream: std::os::unix::net::UnixStream,
}

impl IpcClient {
    pub const DEFAULT_IO_TIMEOUT: Duration = Duration::from_secs(30);

    pub fn connect(socket_path: &Path) -> Result<Self, IpcClientError> {
        let stream = std::os::unix::net::UnixStream::connect(socket_path)
            .map_err(|source| IpcClientError::ConnectFailed { source })?;
        stream
            .set_read_timeout(Some(Self::DEFAULT_IO_TIMEOUT))
            .map_err(|source| IpcClientError::ConnectFailed { source })?;
        stream
            .set_write_timeout(Some(Self::DEFAULT_IO_TIMEOUT))
            .map_err(|source| IpcClientError::ConnectFailed { source })?;
        Ok(Self { stream })
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> Result<(), IpcClientError> {
        self.stream
            .set_read_timeout(timeout)
            .map_err(|source| IpcClientError::IoError { source })
    }

    pub fn set_write_timeout(&self, timeout: Option<Duration>) -> Result<(), IpcClientError> {
        self.stream
            .set_write_timeout(timeout)
            .map_err(|source| IpcClientError::IoError { source })
    }

    pub fn send_command(
        &mut self,
        command: IpcCommand,
        correlation: u64,
        payload: &IpcPayload,
    ) -> Result<(), IpcClientError> {
        let encoded = postcard::to_allocvec(payload).map_err(|_| IpcClientError::EncodeFailed)?;
        self.send_raw(command, correlation, &encoded)
    }

    pub fn send_raw(
        &mut self,
        command: IpcCommand,
        correlation: u64,
        payload: &[u8],
    ) -> Result<(), IpcClientError> {
        let limit = MaxPayloadBytes::DEFAULT.get();
        if payload.len() > limit {
            return Err(IpcClientError::FrameError {
                source: IpcError::PayloadTooLarge {
                    actual: payload.len(),
                    limit,
                },
            });
        }
        let frame = crate::frame::encode_frame(command, 0, correlation, payload)
            .map_err(|source| IpcClientError::FrameError { source })?;
        self.stream
            .write_all(&frame)
            .map_err(|source| IpcClientError::IoError { source })?;
        self.stream
            .flush()
            .map_err(|source| IpcClientError::IoError { source })?;
        Ok(())
    }

    pub fn recv_response_header(&mut self) -> Result<crate::IpcFrameHeader, IpcClientError> {
        self.recv_response_header_bounded(MaxPayloadBytes::DEFAULT)
    }

    pub fn recv_response_header_bounded(
        &mut self,
        max_payload: MaxPayloadBytes,
    ) -> Result<crate::IpcFrameHeader, IpcClientError> {
        read_frame_header_bounded(&mut self.stream, max_payload)
            .map_err(|source| IpcClientError::FrameError { source })
    }

    pub fn recv_response_payload(
        &mut self,
        header: &crate::IpcFrameHeader,
    ) -> Result<Vec<u8>, IpcClientError> {
        self.recv_response_payload_bounded(header, MaxPayloadBytes::DEFAULT)
    }

    pub fn recv_response_payload_bounded(
        &mut self,
        header: &crate::IpcFrameHeader,
        max_payload: MaxPayloadBytes,
    ) -> Result<Vec<u8>, IpcClientError> {
        read_frame_payload_bounded(&mut self.stream, header, max_payload)
            .map_err(|source| IpcClientError::FrameError { source })
    }

    pub fn recv_response(
        &mut self,
        max_payload: MaxPayloadBytes,
    ) -> Result<(crate::IpcFrameHeader, IpcResponse), IpcClientError> {
        let header = self.recv_response_header_bounded(max_payload)?;
        let payload = self.recv_response_payload_bounded(&header, max_payload)?;
        let (response, remainder) =
            postcard::take_from_bytes(&payload).map_err(|_| IpcClientError::FrameError {
                source: IpcError::ResponseDecodeFailed,
            })?;
        if !remainder.is_empty() {
            return Err(IpcClientError::FrameError {
                source: IpcError::ResponseDecodeFailed,
            });
        }
        Ok((header, response))
    }

    pub fn health(&mut self, correlation: u64) -> Result<(), IpcClientError> {
        self.send_raw(IpcCommand::Health, correlation, &[])
    }

    pub fn shutdown(&mut self, correlation: u64) -> Result<(), IpcClientError> {
        self.send_raw(IpcCommand::Shutdown, correlation, &[])
    }
}

pub fn connect_ipc(socket_path: &Path) -> Result<IpcClient, IpcClientError> {
    IpcClient::connect(socket_path)
}

pub fn send_command(
    client: &mut IpcClient,
    command: IpcCommand,
    correlation: u64,
    payload: &IpcPayload,
) -> Result<(), IpcClientError> {
    client.send_command(command, correlation, payload)
}

pub fn recv_response(
    client: &mut IpcClient,
    max_payload: MaxPayloadBytes,
) -> Result<(crate::IpcFrameHeader, IpcResponse), IpcClientError> {
    client.recv_response(max_payload)
}
