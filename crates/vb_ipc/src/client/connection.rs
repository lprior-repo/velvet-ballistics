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

    pub fn recv_response_header_bounded(
        &mut self,
        max_payload: MaxPayloadBytes,
    ) -> Result<crate::IpcFrameHeader, IpcClientError> {
        read_frame_header_bounded(&mut self.stream, max_payload)
            .map_err(|source| IpcClientError::FrameError { source })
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
        Ok((header, Self::decode_response(&payload)?))
    }

    fn decode_response(payload: &[u8]) -> Result<IpcResponse, IpcClientError> {
        let (response, remainder) =
            postcard::take_from_bytes(payload).map_err(|_| IpcClientError::FrameError {
                source: IpcError::ResponseDecodeFailed,
            })?;
        if !remainder.is_empty() {
            return Err(IpcClientError::FrameError {
                source: IpcError::ResponseDecodeFailed,
            });
        }
        Ok(response)
    }

    #[cfg(feature = "test-util")]
    pub fn fuzz_response(payload: &[u8]) -> Result<IpcResponse, IpcClientError> {
        Self::decode_response(payload)
    }

    pub fn health(&mut self, correlation: u64) -> Result<(), IpcClientError> {
        self.send_raw(IpcCommand::Health, correlation, &[])
    }

    pub fn shutdown(&mut self, correlation: u64) -> Result<(), IpcClientError> {
        self.send_raw(IpcCommand::Shutdown, correlation, &[])
    }
}

#[cfg(test)]
mod wire_properties {
    use super::*;
    use proptest::prelude::*;
    use std::io::Read;
    use std::os::unix::net::UnixStream;

    proptest! {
        #[test]
        fn sends_health_frame(correlation in any::<u64>()) {
            let (stream, mut peer) = UnixStream::pair()?;
            let mut client = IpcClient { stream };
            client.send_command(IpcCommand::Health, correlation, &IpcPayload::Health)?;
            drop(client);
            let mut actual = Vec::new();
            peer.read_to_end(&mut actual)?;
            // Postcard unit variant number, not the IPC command number.
            let expected = crate::encode_frame(IpcCommand::Health, 0, correlation, &[9])?;
            prop_assert_eq!(actual, expected);
        }

        #[test]
        fn response_must_consume_frame(correlation in any::<u64>(), tail in prop::collection::vec(any::<u8>(), 0..8)) {
            let (stream, mut peer) = UnixStream::pair()?;
            let mut client = IpcClient { stream };
            let mut payload = vec![1]; // Healthy
            payload.extend_from_slice(&tail);
            peer.write_all(&crate::encode_frame(IpcCommand::Health, 0, correlation, &payload)?)?;
            drop(peer);
            let result = client.recv_response(MaxPayloadBytes::DEFAULT);
            if tail.is_empty() {
                let (header, response) = result?;
                prop_assert_eq!(header.correlation, correlation);
                prop_assert!(matches!(response, IpcResponse::Healthy));
            } else {
                let refused = matches!(result, Err(IpcClientError::FrameError { source: IpcError::ResponseDecodeFailed }));
                prop_assert!(refused);
            }
        }
    }
}
