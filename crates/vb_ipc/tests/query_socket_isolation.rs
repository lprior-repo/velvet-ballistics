#![forbid(unsafe_code)]

use proptest::{prop_assert, prop_assert_eq, test_runner::TestCaseResult};
use std::io::{ErrorKind, Read, Write};
use std::num::NonZeroUsize;
use std::os::unix::net::UnixStream;
use std::time::Duration;
use vb_core::RunId;
use vb_ipc::server::{IpcResponse, IpcServer};
use vb_ipc::{CommandOutcome, IPC_HEADER_LEN, IpcCommand, IpcPayload, encode_frame};
use vb_runtime::{runtime::Runtime, shard::ShardConfig};

fn poll(server: &mut IpcServer, runtime: &mut Runtime) -> TestCaseResult {
    for _ in 0..4 {
        prop_assert!(server.poll_once(runtime, Some(Duration::ZERO))?);
        prop_assert!(server.take_client_error().is_none());
    }
    Ok(())
}

fn quiet(peer: &mut UnixStream) -> TestCaseResult {
    prop_assert_eq!(
        peer.read(&mut [0]).map_err(|e| e.kind()),
        Err(ErrorKind::WouldBlock)
    );
    Ok(())
}

fn reply(
    peer: &mut UnixStream,
    command: IpcCommand,
    id: u64,
    response: IpcResponse,
) -> TestCaseResult {
    let expected = encode_frame(command, 0, id, &postcard::to_allocvec(&response)?)?;
    let mut actual = vec![0; expected.len()];
    peer.read_exact(&mut actual)?;
    prop_assert_eq!(actual, expected, "{:?} correlation {}", command, id);
    Ok(())
}

fn queries() -> [(IpcCommand, IpcPayload, IpcResponse); 3] {
    let run_id = RunId::new(99);
    [
        (
            IpcCommand::ListSetAside,
            IpcPayload::ListSetAside {
                from_run: run_id,
                limit: 1,
            },
            IpcResponse::SetAside {
                entries: vec![],
                total: 0,
                waiting: 0,
                more: false,
            },
        ),
        (
            IpcCommand::CommandOutcome,
            IpcPayload::CommandOutcome { run_id, ticket: 42 },
            IpcResponse::CommandOutcome {
                outcome: CommandOutcome::Unknown,
            },
        ),
        (
            IpcCommand::ListEventsWithStats,
            IpcPayload::ListEventsWithStats {
                run_id,
                from_sequence: 0,
            },
            IpcResponse::RuntimeError {
                message: "run not found".into(),
            },
        ),
    ]
}

#[test]
fn fragmented_query_flags_close_only_the_offending_peer() -> TestCaseResult {
    let path = std::env::temp_dir().join(format!("vbq-{:x}.sock", std::process::id()));
    let mut server = IpcServer::bind(&path)?;
    let mut runtime =
        Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, ShardConfig::default())?;
    let mut healthy = UnixStream::connect(&path)?;
    healthy.set_nonblocking(true)?;
    for (command, payload, response) in queries() {
        let body = postcard::to_allocvec(&payload)?;
        for flags in [1u16, 0x0100] {
            let mut bad = UnixStream::connect(&path)?;
            bad.set_nonblocking(true)?;
            let id = 0x1234_5678_0000_0000 | (u64::from(flags) << 16) | u64::from(command.as_u16());
            let mut header = encode_frame(command, 0, id, &body)?;
            header.truncate(IPC_HEADER_LEN);
            // Bypass the validating encoder only for the two flag bytes.
            header
                .get_mut(8..10)
                .ok_or_else(|| std::io::Error::other("missing flags"))?
                .copy_from_slice(&flags.to_le_bytes());
            let (last, incomplete) = header
                .split_last()
                .ok_or_else(|| std::io::Error::other("empty header"))?;
            for fragment in incomplete.chunks_exact(1) {
                bad.write_all(fragment)?;
                poll(&mut server, &mut runtime)?;
                quiet(&mut bad)?;
            }
            // The refusal must not wait for the declared body. Another peer
            // already has a partial valid request buffered across the close.
            let valid = encode_frame(command, 0, !id, &body)?;
            let (prefix, suffix) = valid
                .split_at_checked(9)
                .ok_or_else(|| std::io::Error::other("short frame"))?;
            healthy.write_all(prefix)?;
            poll(&mut server, &mut runtime)?;
            quiet(&mut healthy)?;
            bad.write_all(std::slice::from_ref(last))?;
            poll(&mut server, &mut runtime)?;
            let message = if flags == 1 {
                format!("invalid flags for IPC command {command:?}: flags=0x0001")
            } else {
                format!(
                    "reserved flag bits set for IPC command {command:?}: actual=0x0100, reserved_mask=0xff00"
                )
            };
            reply(&mut bad, command, id, IpcResponse::FrameError { message })?;
            prop_assert_eq!(bad.read(&mut [0])?, 0);
            quiet(&mut healthy)?;
            healthy.write_all(suffix)?;
            poll(&mut server, &mut runtime)?;
            reply(&mut healthy, command, !id, response.clone())?;
            quiet(&mut healthy)?;

            // A replacement connection can reuse the refused correlation without
            // inheriting a stale error, buffered bytes or close policy.
            let mut next = UnixStream::connect(&path)?;
            next.set_nonblocking(true)?;
            next.write_all(&encode_frame(command, 0, id, &body)?)?;
            poll(&mut server, &mut runtime)?;
            reply(&mut next, command, id, response.clone())?;
            quiet(&mut next)?;
        }
    }
    Ok(())
}
