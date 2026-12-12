#![forbid(unsafe_code)]

mod connection;
mod error;

pub use connection::{IpcClient, connect_ipc, recv_response, send_command};
pub use error::IpcClientError;

#[cfg(test)]
mod tests;
