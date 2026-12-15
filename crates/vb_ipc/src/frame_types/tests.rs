#[cfg(test)]
mod wire_contract {
    use super::super::*;
    use crate::IpcCommand;
    use crate::constants::IPC_HEADER_LEN;
    use bytes::Bytes;

    fn make_valid_header_bytes() -> Result<[u8; IPC_HEADER_LEN], crate::IpcError> {
        let header = IpcFrameHeader::new(IpcCommand::Health, 0, 42, 0);
        header.encode()
    }

    #[test]
    fn decode_rejects_invalid_magic() -> proptest::test_runner::TestCaseResult {
        let mut bytes = make_valid_header_bytes()?;
        bytes[0..4].copy_from_slice(&0xDEADBEEF_u32.to_le_bytes());

        let result = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT);
        proptest::prop_assert_eq!(
            result,
            Err(IpcError::InvalidMagic {
                actual: 0xDEADBEEF_u32,
            })
        );
        Ok(())
    }

    #[test]
    fn decode_rejects_unsupported_version() -> proptest::test_runner::TestCaseResult {
        let mut bytes = make_valid_header_bytes()?;
        bytes[4..6].copy_from_slice(&99u16.to_le_bytes());

        let result = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT);
        proptest::prop_assert_eq!(result, Err(IpcError::UnsupportedVersion { actual: 99 }));
        Ok(())
    }

    #[test]
    fn decode_rejects_nonzero_reserved_field() -> proptest::test_runner::TestCaseResult {
        let mut bytes = make_valid_header_bytes()?;
        bytes[10..12].copy_from_slice(&7u16.to_le_bytes());

        let result = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT);
        proptest::prop_assert_eq!(result, Err(IpcError::ReservedNonZero { actual: 7 }));
        Ok(())
    }

    #[test]
    fn decode_rejects_payload_too_large() -> proptest::test_runner::TestCaseResult {
        let mut bytes = make_valid_header_bytes()?;
        let limit = u32::try_from(MaxPayloadBytes::DEFAULT.get())?;
        let oversized = limit.saturating_add(1);
        bytes[20..24].copy_from_slice(&oversized.to_le_bytes());

        let result = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT);
        proptest::prop_assert_eq!(
            result,
            Err(IpcError::PayloadTooLarge {
                actual: usize::try_from(oversized)?,
                limit: MaxPayloadBytes::DEFAULT.get(),
            })
        );
        Ok(())
    }

    #[test]
    fn new_rejects_payload_length_mismatch() {
        let header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 10);
        let payload = Bytes::from(vec![0u8; 5]);

        let result = IpcFrame::new(header, payload, MaxPayloadBytes::DEFAULT);
        assert_eq!(
            result,
            Err(IpcError::PayloadLengthMismatch {
                header: 10,
                actual: 5,
            })
        );
    }

    #[test]
    fn header_getter_returns_expected_value() -> proptest::test_runner::TestCaseResult {
        let expected = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 0);
        let frame = IpcFrame::new(expected, Bytes::new(), MaxPayloadBytes::DEFAULT)?;

        proptest::prop_assert_eq!(frame.header(), expected);
        Ok(())
    }

    #[test]
    fn payload_getter_returns_expected_value() -> proptest::test_runner::TestCaseResult {
        let payload_data = vec![0xAB, 0xCD, 0xEF];
        let header =
            IpcFrameHeader::new(IpcCommand::Health, 0, 1, u32::try_from(payload_data.len())?);
        let frame = IpcFrame::new(
            header,
            Bytes::from(payload_data.clone()),
            MaxPayloadBytes::DEFAULT,
        )?;

        proptest::prop_assert_eq!(frame.payload().bytes().as_ref(), payload_data.as_slice());
        Ok(())
    }

    #[test]
    fn decode_frame_propagates_header_errors() -> proptest::test_runner::TestCaseResult {
        let mut bytes = make_valid_header_bytes()?;
        bytes[0..4].copy_from_slice(&0u32.to_le_bytes());

        let result = decode_frame(&bytes, Bytes::new(), MaxPayloadBytes::DEFAULT);
        proptest::prop_assert_eq!(result, Err(IpcError::InvalidMagic { actual: 0 }));
        Ok(())
    }

    #[test]
    fn decode_frame_succeeds_with_valid_header_and_payload() -> proptest::test_runner::TestCaseResult
    {
        let payload_data = vec![0x01, 0x02, 0x03];
        let header =
            IpcFrameHeader::new(IpcCommand::Health, 0, 7, u32::try_from(payload_data.len())?);
        let header_bytes = header.encode()?;

        let result = decode_frame(
            &header_bytes,
            Bytes::from(payload_data.clone()),
            MaxPayloadBytes::DEFAULT,
        );
        let frame = result?;
        proptest::prop_assert_eq!(frame.header(), header);
        proptest::prop_assert_eq!(frame.payload().bytes().as_ref(), payload_data.as_slice());
        Ok(())
    }

    #[test]
    fn new_rejects_reserved_flag_bits() {
        let header = IpcFrameHeader::new(IpcCommand::SubmitRun, 0x0100, 1, 0);
        let result = IpcFrame::new(header, Bytes::new(), MaxPayloadBytes::DEFAULT);
        assert_eq!(
            result,
            Err(IpcError::ReservedBitsSet {
                command: IpcCommand::SubmitRun,
                actual: 0x0100,
                reserved_mask: CommandFlags::reserved_global_mask(),
            })
        );
    }

    #[test]
    fn new_rejects_invalid_command_flags() {
        let header = IpcFrameHeader::new(IpcCommand::Health, 0x0001, 1, 0);
        let result = IpcFrame::new(header, Bytes::new(), MaxPayloadBytes::DEFAULT);
        assert_eq!(
            result,
            Err(IpcError::InvalidCommandFlags {
                command: IpcCommand::Health,
                flags: 0x0001,
            })
        );
    }

    #[test]
    fn new_accepts_valid_command_flags() {
        let header = IpcFrameHeader::new(IpcCommand::InspectRun, 0x0003, 9, 0);
        let result = IpcFrame::new(header, Bytes::new(), MaxPayloadBytes::DEFAULT);
        assert_eq!(result.map(|frame| frame.header()), Ok(header));
    }

    #[test]
    fn decode_rejects_reserved_flag_bits() {
        let header = IpcFrameHeader::new(IpcCommand::DrainTrace, 0x8000, 5, 0);
        let result = header
            .encode()
            .map(|bytes| IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT));
        assert_eq!(
            result,
            Ok(Err(IpcError::ReservedBitsSet {
                command: IpcCommand::DrainTrace,
                actual: 0x8000,
                reserved_mask: CommandFlags::reserved_global_mask(),
            }))
        );
    }

    #[test]
    fn decode_rejects_invalid_command_flags() {
        let header = IpcFrameHeader::new(IpcCommand::InspectRun, 0x0004, 5, 0);
        let result = header
            .encode()
            .map(|bytes| IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT));
        assert_eq!(
            result,
            Ok(Err(IpcError::InvalidCommandFlags {
                command: IpcCommand::InspectRun,
                flags: 0x0004,
            }))
        );
    }
}
