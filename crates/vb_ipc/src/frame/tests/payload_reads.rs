use super::*;

#[test]
fn read_frame_payload_rejects_oversized_payload_before_allocating() {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, u32::MAX);
    let mut cursor = std::io::Cursor::new(b"unread");
    let result = read_frame_payload(&mut cursor, &header);
    assert_eq!(cursor.position(), 0);
    let expected_len = usize::try_from(u32::MAX).unwrap_or(usize::MAX);
    assert_eq!(
        result,
        Err(IpcError::PayloadTooLarge {
            actual: expected_len,
            limit: MaxPayloadBytes::DEFAULT.get(),
        })
    );
}

#[test]
fn read_frame_payload_reads_multi_chunk_payload_without_overreading()
-> proptest::test_runner::TestCaseResult {
    let payload_len: usize = 9000;
    let mut stream_bytes = vec![0x5A_u8; payload_len];
    stream_bytes.extend_from_slice(b"NEXT");
    let header_len = u32::try_from(payload_len)?;
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 7, header_len);
    let mut cursor = std::io::Cursor::new(stream_bytes.as_slice());

    let result = read_frame_payload_bounded(&mut cursor, &header, MaxPayloadBytes::DEFAULT);
    proptest::prop_assert_eq!(result, Ok(vec![0x5A; payload_len]));
    proptest::prop_assert_eq!(
        usize::try_from(cursor.position()),
        Ok(payload_len),
        "reader must not consume bytes past payload_len"
    );
    Ok(())
}

#[test]
fn read_frame_payload_retries_on_interrupted_read() -> proptest::test_runner::TestCaseResult {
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
    let header_len = u32::try_from(expected.len())?;
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 9, header_len);
    let mut reader = InterruptedOnceReader {
        data: expected,
        pos: 0,
        interrupted: false,
    };

    let result = read_frame_payload_bounded(&mut reader, &header, MaxPayloadBytes::DEFAULT);
    proptest::prop_assert_eq!(result.as_deref(), Ok(expected.as_slice()));
    Ok(())
}

#[test]
fn read_frame_payload_bounded_fails_cleanly_on_truncated_large_declaration()
-> proptest::test_runner::TestCaseResult {
    let declared_len = u32::try_from(MaxPayloadBytes::DEFAULT.get())?;
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 11, declared_len);
    let mut cursor = std::io::Cursor::new(&[][..]);
    let result = read_frame_payload_bounded(&mut cursor, &header, MaxPayloadBytes::DEFAULT);
    proptest::prop_assert_eq!(result, Err(IpcError::PayloadDecodeFailed));
    Ok(())
}
