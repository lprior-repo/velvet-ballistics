//! Chunked payload-read regression tests for `read_frame_payload` and
//! `read_frame_payload_bounded` (vb-vbdhm kit integration).
//!
//! Covers the behaviors the release kit added to the payload reader:
//! - oversized declarations rejected before any payload allocation,
//! - multi-chunk streaming reads that never over-consume the stream,
//! - `Interrupted` transient errors retried inside the chunked reader,
//! - clean `PayloadDecodeFailed` on a truncated large declaration.

use super::*;

/// vb-vbdhm: a header declaring `u32::MAX` payload bytes is rejected by
/// the bound check before the reader allocates or reads anything.
#[test]
fn read_frame_payload_rejects_oversized_payload_before_allocating() {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, u32::MAX);
    let mut cursor = std::io::Cursor::new(&[][..]);
    let result = read_frame_payload(&mut cursor, &header);
    let expected_len = usize::try_from(u32::MAX).unwrap_or(usize::MAX);
    assert_eq!(
        result,
        Err(IpcError::PayloadTooLarge {
            actual: expected_len,
            limit: MaxPayloadBytes::DEFAULT.get(),
        })
    );
}

/// vb-vbdhm: a payload larger than one 4 KiB chunk is streamed fully and
/// the reader stops exactly at `payload_len` without consuming trailing
/// stream bytes.
#[test]
fn read_frame_payload_reads_multi_chunk_payload_without_overreading() {
    let payload_len: usize = 9000;
    let mut stream_bytes = vec![0x5A_u8; payload_len];
    stream_bytes.extend_from_slice(b"NEXT");
    let Ok(header_len) = u32::try_from(payload_len) else {
        assert_eq!(Some("u32 overflow"), None::<&str>);
        return;
    };
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 7, header_len);
    let mut cursor = std::io::Cursor::new(stream_bytes.as_slice());

    let result = read_frame_payload_bounded(&mut cursor, &header, MaxPayloadBytes::DEFAULT);
    assert_ok!(result, "multi-chunk payload read should succeed");
    let Ok(payload) = result else {
        return;
    };
    assert_eq!(payload.len(), payload_len);
    assert!(payload.iter().all(|&byte| byte == 0x5A));
    assert_eq!(
        usize::try_from(cursor.position()),
        Ok(payload_len),
        "reader must not consume bytes past payload_len"
    );
}

/// vb-vbdhm: a transient `Interrupted` error on the first read is retried
/// and the payload still decodes to the exact expected bytes.
#[test]
fn read_frame_payload_retries_on_interrupted_read() {
    struct InterruptedOnceReader<'a> {
        data: &'a [u8],
        pos: usize,
        interrupted: bool,
    }

    impl std::io::Read for InterruptedOnceReader<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if !self.interrupted {
                self.interrupted = true;
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Interrupted,
                    "transient interrupt",
                ));
            }
            let Some(remaining) = self.data.get(self.pos..) else {
                return Ok(0);
            };
            let count = remaining.len().min(buf.len()).min(3);
            let (Some(src), Some(dst)) = (remaining.get(..count), buf.get_mut(..count)) else {
                return Ok(0);
            };
            dst.copy_from_slice(src);
            self.pos = self.pos.saturating_add(count);
            Ok(count)
        }
    }

    let expected = b"hello-interrupted-world";
    let Ok(header_len) = u32::try_from(expected.len()) else {
        assert_eq!(Some("u32 overflow"), None::<&str>);
        return;
    };
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 9, header_len);
    let mut reader = InterruptedOnceReader {
        data: expected,
        pos: 0,
        interrupted: false,
    };

    let result = read_frame_payload_bounded(&mut reader, &header, MaxPayloadBytes::DEFAULT);
    assert_eq!(result, Ok(expected.to_vec()));
}

/// vb-vbdhm: a declaration within bounds whose stream is empty (truncated
/// frame) fails cleanly with `PayloadDecodeFailed` instead of looping or
/// over-allocating.
#[test]
fn read_frame_payload_bounded_fails_cleanly_on_truncated_large_declaration() {
    let max_default = MaxPayloadBytes::DEFAULT.get();
    let Ok(declared_len) = u32::try_from(max_default) else {
        assert_eq!(Some("u32 overflow"), None::<&str>);
        return;
    };
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 11, declared_len);
    let mut cursor = std::io::Cursor::new(&[][..]);
    let result = read_frame_payload_bounded(&mut cursor, &header, MaxPayloadBytes::DEFAULT);
    assert_eq!(result, Err(IpcError::PayloadDecodeFailed));
}