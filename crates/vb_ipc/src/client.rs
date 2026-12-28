#![forbid(unsafe_code)]

mod connection;
mod error;

pub use connection::IpcClient;
pub use error::IpcClientError;

#[cfg(test)]
mod tests;
