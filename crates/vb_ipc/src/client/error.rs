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
}
