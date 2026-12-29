use bytes::Bytes;
use proptest::prelude::*;
use proptest::test_runner::TestCaseResult;
use vb_core::RunId;
use vb_ipc::{
    IPC_HEADER_LEN, IpcCommand, IpcError, IpcFrameHeader, IpcPayload, MaxPayloadBytes,
    decode_frame, decode_frame_payload, decode_payload, encode_frame, encode_payload,
    read_frame_header, read_frame_payload,
};

#[test]
fn query_tags_have_no_aliases_in_the_wire_namespace() -> TestCaseResult {
    use IpcCommand::*;
    let known = [
        (1, SubmitRun),
        (2, SubmitRunInline),
        (3, CancelRun),
        (4, InspectRun),
        (5, ListEvents),
        (6, AnswerAsk),
        (7, CompleteAction),
        (8, FailAction),
        (9, DrainTrace),
        (10, Health),
        (11, Shutdown),
        (18, SubmitBoundGateDecision),
        (19, InspectPendingAsk),
        (20, ListSetAside),
        (21, CommandOutcome),
        (22, ListEventsWithStats),
    ];
    for tag in 0..=u16::MAX {
        let decoded = IpcCommand::from_u16(tag)?;
        let expected = known.iter().find(|(id, _)| *id == tag);
        prop_assert_eq!(decoded, expected.map_or(UnknownCommand(tag), |pair| pair.1));
        prop_assert_eq!(decoded.as_u16(), tag);
    }
    Ok(())
}

fn read_query(mut input: &[u8]) -> Result<IpcPayload, IpcError> {
    let header = read_frame_header(&mut input)?;
    let payload = read_frame_payload(&mut input, &header)?;
    decode_frame_payload(&header, &payload)
}

fn check_cuts(frame: &[u8], header: IpcFrameHeader, body: &[u8]) -> TestCaseResult {
    for cut in 0..frame.len() {
        let error = if cut < IPC_HEADER_LEN {
            IpcError::HeaderDecodeFailed
        } else {
            IpcError::PayloadDecodeFailed
        };
        prop_assert_eq!(
            read_query(
                frame
                    .get(..cut)
                    .ok_or_else(|| TestCaseError::fail("frame cut outside frame"))?
            ),
            Err(error),
            "frame cut {}",
            cut
        );
    }
    // Even a sender that adjusts the declared length cannot turn a prefix into a query.
    for cut in 0..body.len() {
        let short = IpcFrameHeader {
            payload_len: u32::try_from(cut)?,
            ..header
        };
        prop_assert_eq!(
            decode_frame_payload(
                &short,
                body.get(..cut)
                    .ok_or_else(|| TestCaseError::fail("body cut outside payload"))?
            ),
            Err(IpcError::PayloadDecodeFailed)
        );
    }
    Ok(())
}

fn check_malformed(header: IpcFrameHeader, body: &[u8], extra: u8) -> TestCaseResult {
    let mut extended = body.to_vec();
    extended.push(extra);
    let mismatch = IpcError::PayloadLengthMismatch {
        header: body.len(),
        actual: extended.len(),
    };
    prop_assert_eq!(decode_frame_payload(&header, &extended), Err(mismatch));
    let longer = IpcFrameHeader {
        payload_len: u32::try_from(extended.len())?,
        ..header
    };
    prop_assert_eq!(
        decode_frame_payload(&longer, &extended),
        Err(IpcError::PayloadDecodeFailed)
    );
    let mut invalid = body.to_vec();
    *invalid
        .first_mut()
        .ok_or_else(|| TestCaseError::fail("missing query tag"))? = 0x7f;
    prop_assert_eq!(
        decode_frame_payload(&header, &invalid),
        Err(IpcError::PayloadDecodeFailed)
    );
    Ok(())
}

fn check_query(
    tag: u8,
    command: IpcCommand,
    payload: IpcPayload,
    body: Vec<u8>,
    correlation: u64,
    extra: u8,
) -> TestCaseResult {
    let limit = MaxPayloadBytes::DEFAULT;
    let encoded = encode_payload(&payload, limit)?;
    let frame = encode_frame(command, 0, correlation, encoded.bytes())?;
    let mut expected = vec![84, 76, 66, 86, 1, 0, tag, 0, 0, 0, 0, 0];
    expected.extend_from_slice(&correlation.to_le_bytes());
    let len = u32::try_from(body.len())?;
    expected.extend_from_slice(&len.to_le_bytes());
    expected.extend_from_slice(&body);
    prop_assert_eq!(&frame, &expected);
    let (raw, bytes) = frame.split_at(IPC_HEADER_LEN);
    let decoded = decode_frame(raw.try_into()?, Bytes::copy_from_slice(bytes), limit)?;
    prop_assert_eq!(
        decoded.header(),
        IpcFrameHeader::new(command, 0, correlation, len)
    );
    prop_assert_eq!(decode_payload(decoded.payload())?, payload.clone());
    prop_assert_eq!(read_query(&frame)?, payload);
    check_cuts(&frame, decoded.header(), &body)?;
    check_malformed(decoded.header(), &body, extra)
}

proptest! {
    #[test]
    fn query_frames_are_exact_and_reject_every_truncation(
        run in any::<u64>(), limit in any::<u32>(), value in any::<u64>(),
        correlation in any::<u64>(), extra in any::<u8>(),
    ) {
        let run_id = RunId::new(run);
        // Tuple fixtures use primitive fields, independent of enum order and RunId encoding.
        check_query(20, IpcCommand::ListSetAside,
            IpcPayload::ListSetAside { from_run: run_id, limit },
            postcard::to_allocvec(&(16u8, run, limit))?, correlation, extra)?;
        check_query(21, IpcCommand::CommandOutcome,
            IpcPayload::CommandOutcome { run_id, ticket: value },
            postcard::to_allocvec(&(17u8, run, value))?, correlation, extra)?;
        check_query(22, IpcCommand::ListEventsWithStats,
            IpcPayload::ListEventsWithStats { run_id, from_sequence: value },
            postcard::to_allocvec(&(18u8, run, value))?, correlation, extra)?;
    }
}
