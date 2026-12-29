use super::{IpcPayload, IpcTraceEvent};
use crate::server::IpcResponse;
use vb_core::{ActionId, ActionTicket, RunId, SeqNo, SlotIdx, StepIdx};

#[derive(Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
enum OldQueryPayload {
    _0,
    _1,
    _2,
    _3,
    _4,
    _5,
    _6,
    _7,
    _8,
    _9,
    _10,
    _11,
    _12,
    _13,
    _14,
    _15,
    ListSetAside { from_run: RunId, limit: u32 },
    CommandOutcome { run_id: RunId, ticket: u64 },
    ListEventsWithStats { run_id: RunId, from_sequence: u64 },
}

#[derive(Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
enum OldQueryResponse {
    _0,
    _1,
    _2,
    _3,
    _4,
    _5,
    _6,
    _7,
    _8,
    _9,
    _10,
    _11,
    _12,
    _13,
    _14,
    _15,
    _16,
    _17,
    CommandOutcome {
        outcome: crate::payloads::CommandOutcome,
    },
    EventsWithStats {
        events: Vec<IpcTraceEvent>,
        dropped: u64,
    },
}

#[test]
fn ask_boundary_wire_tags_and_field_order_are_stable() -> crate::test_assertions::TestResult {
    let run_id = RunId::new(1);
    let fixtures: &[(&[u8], IpcPayload)] = &[
        (
            &[5, 1, 2, 1, 42, 0],
            IpcPayload::AnswerAsk {
                run_id,
                ticket: 2,
                answer: vec![42],
                taint: None,
            },
        ),
        (
            &[14, 1, 2, 3, 1, 42, 0],
            IpcPayload::AnswerAskBound {
                run_id,
                ticket: 2,
                boundary_seq: 3,
                answer: vec![42],
                taint: None,
            },
        ),
        (&[15, 1], IpcPayload::InspectPendingAsk { run_id }),
    ];
    for (bytes, payload) in fixtures {
        check_assert_eq!(postcard::to_allocvec(payload)?.as_slice(), *bytes);
        check_assert_eq!(
            postcard::take_from_bytes::<IpcPayload>(bytes)?,
            (payload.clone(), &[][..])
        );
    }
    let responses: &[(&[u8], IpcResponse)] = &[
        (&[0, 1], IpcResponse::AcceptedRun { run_id: 1 }),
        (&[6], IpcResponse::BadRequest),
        (
            &[15, 1, 2, 3, 4],
            IpcResponse::PendingAsk {
                run_id: 1,
                ask_step: StepIdx::new(2),
                answer_slot: SlotIdx::new(3),
                boundary_seq: 4,
            },
        ),
        (&[16], IpcResponse::NoPendingAsk),
    ];
    for (bytes, response) in responses {
        check_assert_eq!(postcard::to_allocvec(response)?.as_slice(), *bytes);
        check_assert_eq!(
            postcard::take_from_bytes::<IpcResponse>(bytes)?,
            (response.clone(), &[][..])
        );
    }
    Ok(())
}

#[test]
fn ticketed_result_wire_tags_and_field_order_are_stable() -> crate::test_assertions::TestResult {
    let ticket = ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(2),
        seq: SeqNo::new(3),
        action: ActionId::new(4),
        run_attempt: 5,
        attempt: 6,
        idempotency_key: 7,
        capacity: 8,
        fencing_token: 9,
    };
    for (tag, payload) in [
        (
            12,
            IpcPayload::CompleteActionTicket {
                ticket,
                output: vec![42],
            },
        ),
        (
            13,
            IpcPayload::FailActionTicket {
                ticket,
                error: vec![42],
            },
        ),
    ] {
        let bytes = [tag, 1, 2, 3, 4, 5, 6, 7, 8, 9, 1, 42];
        check_assert_eq!(
            postcard::to_allocvec(&payload)?.as_slice(),
            bytes.as_slice()
        );
        check_assert_eq!(
            postcard::take_from_bytes::<IpcPayload>(&bytes)?,
            (payload, &[][..])
        );
    }
    Ok(())
}

#[test]
fn query_wire_tags_and_field_order_are_stable() -> crate::test_assertions::TestResult {
    let run_id = RunId::new(1);
    let fixtures: &[(&[u8], IpcPayload)] = &[
        (
            &[16, 1, 7],
            IpcPayload::ListSetAside {
                from_run: run_id,
                limit: 7,
            },
        ),
        (
            &[17, 1, 9],
            IpcPayload::CommandOutcome { run_id, ticket: 9 },
        ),
        (
            &[18, 1, 3],
            IpcPayload::ListEventsWithStats {
                run_id,
                from_sequence: 3,
            },
        ),
    ];
    for (bytes, payload) in fixtures {
        check_assert_eq!(postcard::to_allocvec(payload)?.as_slice(), *bytes);
        check_assert_eq!(
            postcard::take_from_bytes::<IpcPayload>(bytes)?,
            (payload.clone(), &[][..])
        );
    }
    let responses: &[(&[u8], IpcResponse)] = &[
        (
            &[18, 0],
            IpcResponse::CommandOutcome {
                outcome: crate::payloads::CommandOutcome::Applied,
            },
        ),
        (
            &[19, 0, 0],
            IpcResponse::EventsWithStats {
                events: vec![],
                dropped: 0,
            },
        ),
        (
            &[17, 0, 0, 0, 0],
            IpcResponse::SetAside {
                entries: vec![],
                waiting: 0,
                total: 0,
                more: false,
            },
        ),
    ];
    for (bytes, response) in responses {
        check_assert_eq!(postcard::to_allocvec(response)?.as_slice(), *bytes);
        check_assert_eq!(
            postcard::take_from_bytes::<IpcResponse>(bytes)?,
            (response.clone(), &[][..])
        );
    }
    Ok(())
}

#[test]
fn query_wire_is_bidirectionally_compatible_with_old_decoder_fixture()
-> crate::test_assertions::TestResult {
    let run_id = RunId::new(7);
    let old_request_bytes = [18, 7, 9];
    let current_request = postcard::take_from_bytes::<IpcPayload>(&old_request_bytes)?.0;
    check_assert_eq!(
        current_request,
        IpcPayload::ListEventsWithStats {
            run_id,
            from_sequence: 9,
        }
    );

    let current_request = IpcPayload::ListEventsWithStats {
        run_id,
        from_sequence: 9,
    };
    let encoded = postcard::to_allocvec(&current_request)?;
    check_assert_eq!(encoded, old_request_bytes);
    check_assert_eq!(
        postcard::take_from_bytes::<OldQueryPayload>(&encoded)?.0,
        OldQueryPayload::ListEventsWithStats {
            run_id,
            from_sequence: 9,
        }
    );

    let old_response_bytes = [19, 0, 3];
    let current_response = postcard::take_from_bytes::<IpcResponse>(&old_response_bytes)?.0;
    check_assert_eq!(
        current_response,
        IpcResponse::EventsWithStats {
            events: vec![],
            dropped: 3,
        }
    );

    let current_response = IpcResponse::EventsWithStats {
        events: vec![],
        dropped: 3,
    };
    let encoded = postcard::to_allocvec(&current_response)?;
    check_assert_eq!(encoded, old_response_bytes);
    check_assert_eq!(
        postcard::take_from_bytes::<OldQueryResponse>(&encoded)?.0,
        OldQueryResponse::EventsWithStats {
            events: vec![],
            dropped: 3,
        }
    );
    Ok(())
}
