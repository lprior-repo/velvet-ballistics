#![forbid(unsafe_code)]

use crate::IpcError;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum IpcServerError {
    #[error("bind failed: {source}")]
    BindFailed { source: std::io::Error },
    #[error("poll failed: {source}")]
    PollFailed { source: std::io::Error },
    #[error("accept failed: {source}")]
    AcceptFailed { source: std::io::Error },
    #[error("too many clients")]
    TooManyClients,
    #[error("response encode failed")]
    ResponseEncodeFailed,
    #[error("previous IPC response is still pending")]
    ResponsePending,
    #[error("IPC submission failed: {source}")]
    SubmissionFailed { source: vb_runtime::RuntimeError },
    #[error("request read failed: {source}")]
    RequestReadFailed { source: std::io::Error },
    #[error("response write failed: {source}")]
    ResponseWriteFailed { source: std::io::Error },
    #[error("incomplete IPC frame")]
    IncompleteFrame,
    #[error("IPC read buffer exceeded configured frame bound")]
    ReadBufferTooLarge,
    #[error("invalid IPC frame: {source}")]
    FrameInvalid { source: IpcError },
}

impl PartialEq for IpcServerError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::BindFailed { source: a }, Self::BindFailed { source: b }) => {
                a.kind() == b.kind() && a.to_string() == b.to_string()
            }
            (Self::PollFailed { source: a }, Self::PollFailed { source: b }) => {
                a.kind() == b.kind() && a.to_string() == b.to_string()
            }
            (Self::AcceptFailed { source: a }, Self::AcceptFailed { source: b }) => {
                a.kind() == b.kind() && a.to_string() == b.to_string()
            }
            (Self::TooManyClients, Self::TooManyClients) => true,
            (Self::ResponseEncodeFailed, Self::ResponseEncodeFailed) => true,
            (Self::ResponsePending, Self::ResponsePending) => true,
            (Self::SubmissionFailed { source: a }, Self::SubmissionFailed { source: b }) => a == b,
            (Self::RequestReadFailed { source: a }, Self::RequestReadFailed { source: b }) => {
                a.kind() == b.kind() && a.to_string() == b.to_string()
            }
            (Self::ResponseWriteFailed { source: a }, Self::ResponseWriteFailed { source: b }) => {
                a.kind() == b.kind() && a.to_string() == b.to_string()
            }
            (Self::IncompleteFrame, Self::IncompleteFrame) => true,
            (Self::ReadBufferTooLarge, Self::ReadBufferTooLarge) => true,
            (Self::FrameInvalid { source: a }, Self::FrameInvalid { source: b }) => a == b,
            _ => false,
        }
    }
}

impl Eq for IpcServerError {}

impl IpcServerError {
    #[must_use]
    pub fn runtime_code(&self) -> Option<&'static str> {
        match self {
            Self::IncompleteFrame => Some(IpcError::IPC_FRAME_INVALID_RUNTIME_CODE),
            Self::ReadBufferTooLarge => Some(IpcError::IPC_PAYLOAD_TOO_LARGE_RUNTIME_CODE),
            Self::FrameInvalid { source } => source.runtime_code(),
            Self::TooManyClients => Some(IpcError::QUEUE_FULL_RUNTIME_CODE),
            Self::SubmissionFailed { source } => source.runtime_code(),
            Self::BindFailed { .. }
            | Self::PollFailed { .. }
            | Self::AcceptFailed { .. }
            | Self::ResponseEncodeFailed
            | Self::ResponsePending
            | Self::RequestReadFailed { .. }
            | Self::ResponseWriteFailed { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests;
