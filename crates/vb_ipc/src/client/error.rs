#![forbid(unsafe_code)]

use crate::IpcError;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum IpcClientError {
    #[error("connect failed: {source}")]
    ConnectFailed { source: std::io::Error },
    #[error("io error: {source}")]
    IoError { source: std::io::Error },
    #[error("frame error: {source}")]
    FrameError { source: IpcError },
    #[error("payload encode failed")]
    EncodeFailed,
    #[error(
        "server refused {command:?} (BadRequest). Older IPC v1 servers do not support this query"
    )]
    QueryRefused { command: crate::IpcCommand },
}
