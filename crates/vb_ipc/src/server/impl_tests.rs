#![forbid(unsafe_code)]

use crate::tests::temp_socket_path;
use std::io::{Read, Write};
use std::num::NonZeroUsize;
use std::time::Duration;

use mio::net::UnixStream;

use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;

use super::error::IpcServerError;
use super::{IpcResponse, IpcServer, serve_ipc};
use crate::IPC_HEADER_LEN;
use crate::IPC_MAGIC;
use crate::IPC_VERSION;
use crate::IpcCommand;
use crate::IpcFrameHeader;
use crate::IpcPayload;
use crate::MaxPayloadBytes;
use vb_core::{RunId, WorkflowDigest};

fn make_runtime() -> Result<Runtime, vb_runtime::RuntimeError> {
    let config = ShardConfig {
        policy: vb_core::policy::RuntimePolicy::Relaxed,
        ..ShardConfig::default()
    };
    Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)
}

fn make_client(server_path: &std::path::Path) -> std::io::Result<UnixStream> {
    UnixStream::connect(server_path)
}

fn build_frame(command: IpcCommand, correlation: u64, payload_bytes: &[u8]) -> Vec<u8> {
    let header = IpcFrameHeader::new(
        command,
        0,
        correlation,
        u32::try_from(payload_bytes.len()).unwrap_or_default(),
    );
    let Ok(encoded) = header.encode() else {
        return Vec::new();
    };
    let mut frame = encoded.to_vec();
    frame.extend_from_slice(payload_bytes);
    frame
}

fn read_exact_timeout(stream: &mut dyn Read, n: usize) -> Result<Vec<u8>, std::io::Error> {
    let mut buf = vec![0u8; n];
    let mut read_total = 0usize;
    let start = std::time::Instant::now();
    while read_total < n {
        if start.elapsed() >= Duration::from_secs(2) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "response deadline exceeded",
            ));
        }
        match stream.read(
            buf.get_mut(read_total..)
                .ok_or_else(|| std::io::Error::other("read offset exceeds buffer"))?,
        ) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "eof",
                ));
            }
            Ok(count) => read_total = read_total.saturating_add(count),
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::yield_now();
            }
            Err(e) => return Err(e),
        }
    }
    Ok(buf)
}

include!("impl_tests/tests_bind_poll.rs");

include!("impl_tests/tests_dispatch.rs");

include!("impl_tests/tests_frames.rs");

include!("impl_tests/tests_resolver.rs");

include!("impl_tests/tests_roundtrip.rs");

include!("impl_tests/tests_handlers.rs");

include!("impl_tests/tests_edges.rs");

#[test]
fn ipc_socket_path_uses_configured_temp_dir() {
    let path = temp_socket_path("configured");
    let base = std::env::temp_dir();
    assert_eq!(path.parent(), Some(base.as_path()));
    assert!(path.as_os_str().as_encoded_bytes().len() < 108);
}

#[path = "impl_tests/partial_write_exact/tests.rs"]
mod partial_write_exact;
