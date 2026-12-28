use super::*;
use std::num::NonZeroUsize;
use vb_core::RunId;
use vb_core::ids::{SlotIdx, StepIdx};
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;

fn run_id(val: u64) -> RunId {
    RunId::new(val)
}

fn make_runtime() -> Result<Runtime, vb_runtime::RuntimeError> {
    let mut config = ShardConfig {
        step_budget_per_tick: 4,
        ..ShardConfig::default()
    };
    config.policy = vb_core::policy::RuntimePolicy::Relaxed;
    Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)
}

pub(in crate::server) fn chain_workflow()
-> Result<vb_core::workflow::CompiledWorkflow, vb_core::WorkflowError> {
    use vb_core::WorkflowDigest;
    use vb_core::ids::{SlotIdx, StepIdx};
    use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts, node};

    let mut nodes = vec![node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: vb_core::ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    )];
    for i in 1u16..10 {
        nodes.push(node(
            StepIdx::new(i),
            CompiledNodeKind::Nop,
            None,
            Some(StepIdx::new(i.saturating_add(1))),
        ));
    }
    nodes.push(node(
        StepIdx::new(10),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    ));
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("chain"),
        digest: WorkflowDigest::from_bytes([4; 32]),
        nodes: Box::from(nodes),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([vb_core::ConstValue::I64(0)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        input_slots: Box::new([]),
        resource_contract: ResourceContract::DEFAULT,
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts)
}

fn submit_and_tick(runtime: &mut Runtime, run_id: RunId) -> proptest::test_runner::TestCaseResult {
    runtime.submit_direct(run_id, chain_workflow()?)?;
    runtime.tick_all()?;
    Ok(())
}

fn encode_drain_trace(run_id: RunId, max_records: u32) -> Result<Vec<u8>, postcard::Error> {
    let payload = IpcPayload::DrainTrace {
        run_id,
        max_records,
    };
    postcard::to_allocvec(&payload)
}

fn roundtrip_ipc_trace_event_kind(
    kind: IpcTraceEventKind,
) -> proptest::test_runner::TestCaseResult {
    let encoded = postcard::to_allocvec(&kind)?;
    let decoded: IpcTraceEventKind = postcard::from_bytes(&encoded)?;
    proptest::prop_assert_eq!(decoded, kind);
    Ok(())
}

#[test]
fn trace_event_kind_maps_step_started() {
    let event = TraceEvent::StepStarted {
        run: run_id(1),
        step: StepIdx::new(5),
    };
    let kind = trace_event_kind(&event);
    assert_eq!(
        kind,
        IpcTraceEventKind::StepStarted {
            run: run_id(1),
            step: StepIdx::new(5),
        }
    );
}

#[test]
fn trace_event_kind_maps_step_ended() {
    let event = TraceEvent::StepEnded {
        run: run_id(2),
        step: StepIdx::new(3),
    };
    let kind = trace_event_kind(&event);
    assert_eq!(
        kind,
        IpcTraceEventKind::StepEnded {
            run: run_id(2),
            step: StepIdx::new(3),
        }
    );
}

#[test]
fn trace_event_kind_maps_slot_written() {
    let event = TraceEvent::SlotWritten {
        run: run_id(4),
        slot: SlotIdx::ZERO,
        value: Vec::new(),
    };
    let kind = trace_event_kind(&event);
    assert_eq!(
        kind,
        IpcTraceEventKind::SlotWritten {
            run: run_id(4),
            slot: SlotIdx::ZERO,
            value: Vec::new(),
        }
    );
}

#[test]
fn trace_event_kind_maps_action_scheduled() {
    let event = TraceEvent::ActionScheduled {
        run: run_id(7),
        step: StepIdx::new(1),
    };
    let kind = trace_event_kind(&event);
    assert_eq!(
        kind,
        IpcTraceEventKind::ActionScheduled {
            run: run_id(7),
            step: StepIdx::new(1),
        }
    );
}

#[test]
fn trace_event_kind_maps_action_completed() {
    let event = TraceEvent::ActionCompleted {
        run: run_id(8),
        step: StepIdx::new(2),
    };
    let kind = trace_event_kind(&event);
    assert_eq!(
        kind,
        IpcTraceEventKind::ActionCompleted {
            run: run_id(8),
            step: StepIdx::new(2),
        }
    );
}

#[test]
fn trace_event_kind_maps_action_failed() {
    let event = TraceEvent::ActionFailed {
        run: run_id(9),
        step: StepIdx::new(3),
        code: vb_core::action::ActionFailureCode::Unknown,
    };
    let kind = trace_event_kind(&event);
    assert_eq!(
        kind,
        IpcTraceEventKind::ActionFailed {
            run: run_id(9),
            step: StepIdx::new(3),
            code: vb_core::action::ActionFailureCode::Unknown,
        }
    );
}

#[test]
fn trace_event_kind_maps_ask_answered() {
    let event = TraceEvent::AskAnswered {
        run: run_id(10),
        step: StepIdx::new(4),
        slot: SlotIdx::ZERO,
    };
    let kind = trace_event_kind(&event);
    assert_eq!(
        kind,
        IpcTraceEventKind::AskAnswered {
            run: run_id(10),
            step: StepIdx::new(4),
            slot: SlotIdx::ZERO,
        }
    );
}

#[test]
fn trace_event_kind_maps_run_submitted() {
    let event = TraceEvent::RunSubmitted { run: run_id(11) };
    let kind = trace_event_kind(&event);
    assert_eq!(kind, IpcTraceEventKind::RunSubmitted { run: run_id(11) });
}

#[test]
fn trace_event_kind_maps_run_finished() {
    let event = TraceEvent::RunFinished { run: run_id(12) };
    let kind = trace_event_kind(&event);
    assert_eq!(kind, IpcTraceEventKind::RunFinished { run: run_id(12) });
}

#[test]
fn trace_event_kind_maps_run_failed() {
    let event = TraceEvent::RunFailed { run: run_id(13) };
    let kind = trace_event_kind(&event);
    assert_eq!(kind, IpcTraceEventKind::RunFailed { run: run_id(13) });
}

#[test]
fn trace_event_kind_maps_run_cancelled() {
    let event = TraceEvent::RunCancelled { run: run_id(14) };
    let kind = trace_event_kind(&event);
    assert_eq!(kind, IpcTraceEventKind::RunCancelled { run: run_id(14) });
}

#[test]
fn typed_events_response_returns_empty_for_no_events() -> proptest::test_runner::TestCaseResult {
    let events: Vec<TraceEvent> = Vec::new();
    let response = typed_events_response(&numbered(events), 0);
    match response {
        IpcResponse::Events { events: evts } => {
            proptest::prop_assert_eq!(evts.len(), 0, "no events should produce empty response");
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected Events, got {other:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn typed_events_response_returns_all_events_from_sequence_zero()
-> proptest::test_runner::TestCaseResult {
    let events = vec![
        TraceEvent::RunSubmitted { run: run_id(1) },
        TraceEvent::RunFinished { run: run_id(1) },
    ];
    let response = typed_events_response(&numbered(events), 0);
    match response {
        IpcResponse::Events { events: evts } => {
            proptest::prop_assert_eq!(evts.len(), 2);
            proptest::prop_assert_eq!(
                evts.first()
                    .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing event"))?
                    .sequence,
                0
            );
            proptest::prop_assert_eq!(
                evts.get(1)
                    .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing event"))?
                    .sequence,
                1
            );
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected Events, got {other:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn typed_events_response_filters_by_from_sequence() -> proptest::test_runner::TestCaseResult {
    let events = vec![
        TraceEvent::RunSubmitted { run: run_id(1) },
        TraceEvent::RunFinished { run: run_id(1) },
        TraceEvent::RunFailed { run: run_id(2) },
    ];
    let response = typed_events_response(&numbered(events), 1);
    match response {
        IpcResponse::Events { events: evts } => {
            proptest::prop_assert_eq!(evts.len(), 2);
            proptest::prop_assert_eq!(
                evts.first()
                    .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing event"))?
                    .sequence,
                1
            );
            proptest::prop_assert_eq!(
                evts.get(1)
                    .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing event"))?
                    .sequence,
                2
            );
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected Events, got {other:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn typed_events_response_filters_all_when_from_sequence_exceeds_count()
-> proptest::test_runner::TestCaseResult {
    let events = vec![TraceEvent::RunSubmitted { run: run_id(1) }];
    let response = typed_events_response(&numbered(events), 10);
    match response {
        IpcResponse::Events { events: evts } => {
            proptest::prop_assert!(
                evts.is_empty(),
                "from_sequence beyond count should yield empty"
            );
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected Events, got {other:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn typed_events_response_preserves_event_kind_mapping() -> proptest::test_runner::TestCaseResult {
    let events = vec![TraceEvent::StepStarted {
        run: run_id(1),
        step: StepIdx::new(0),
    }];
    let response = typed_events_response(&numbered(events), 0);
    match response {
        IpcResponse::Events { events: evts } => {
            proptest::prop_assert_eq!(evts.len(), 1);
            proptest::prop_assert_eq!(
                &evts
                    .first()
                    .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing event"))?
                    .kind,
                &IpcTraceEventKind::StepStarted {
                    run: run_id(1),
                    step: StepIdx::new(0),
                }
            );
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected Events, got {other:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn count_response_trace_returns_trace_count_for_small_count() {
    let response = count_response_trace(42);
    assert_eq!(response, IpcResponse::TraceCount { count: 42 });
}

#[test]
fn count_response_trace_returns_trace_count_for_zero() {
    let response = count_response_trace(0);
    assert_eq!(response, IpcResponse::TraceCount { count: 0 });
}

#[test]
fn count_response_trace_returns_count_out_of_range_for_exceeding_u32()
-> proptest::test_runner::TestCaseResult {
    let response = count_response_trace(
        usize::try_from(u32::MAX)?
            .checked_add(1)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("usize too small"))?,
    );
    match response {
        IpcResponse::CountOutOfRange { actual, limit } => {
            proptest::prop_assert_eq!(
                actual,
                usize::try_from(u32::MAX)?
                    .checked_add(1)
                    .ok_or_else(|| proptest::test_runner::TestCaseError::fail("usize too small"))?
            );
            proptest::prop_assert_eq!(limit, u32::MAX);
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected CountOutOfRange, got {other:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn handle_drain_trace_empty_trace_returns_count_zero() -> proptest::test_runner::TestCaseResult {
    let mut runtime = make_runtime()?;
    let run_id = RunId::new(1);
    submit_and_tick(&mut runtime, run_id)?;
    runtime.drain_trace();
    let payload = encode_drain_trace(run_id, 100)?;
    let response = handle_drain_trace(&payload, &mut runtime);
    proptest::prop_assert_eq!(response, IpcResponse::TraceCount { count: 0 });
    Ok(())
}

#[test]
fn handle_drain_trace_max_records_zero_returns_count_zero() -> proptest::test_runner::TestCaseResult
{
    let mut runtime = make_runtime()?;
    let run_id = RunId::new(1);
    submit_and_tick(&mut runtime, run_id)?;
    let payload = encode_drain_trace(run_id, 0)?;
    let response = handle_drain_trace(&payload, &mut runtime);
    proptest::prop_assert_eq!(response, IpcResponse::TraceCount { count: 0 });
    Ok(())
}

#[test]
fn handle_drain_trace_max_records_greater_than_trace_length()
-> proptest::test_runner::TestCaseResult {
    let mut runtime = make_runtime()?;
    let run_id = RunId::new(1);
    submit_and_tick(&mut runtime, run_id)?;
    let all_events = runtime.drain_trace();
    let count = all_events.iter().filter(|e| e.run_id() == run_id).count();

    let run_id2 = RunId::new(2);
    submit_and_tick(&mut runtime, run_id2)?;
    let payload = encode_drain_trace(run_id2, 1000)?;
    let response = handle_drain_trace(&payload, &mut runtime);
    proptest::prop_assert_eq!(
        response,
        IpcResponse::TraceCount {
            count: u32::try_from(count)?,
        }
    );
    Ok(())
}

#[test]
fn handle_drain_trace_max_records_less_than_trace_length() -> proptest::test_runner::TestCaseResult
{
    let mut runtime = make_runtime()?;
    let run_id = RunId::new(1);
    submit_and_tick(&mut runtime, run_id)?;
    let all_events = runtime.drain_trace();
    let count = all_events.iter().filter(|e| e.run_id() == run_id).count();
    proptest::prop_assert!(count > 2, "need more than 2 events for this test");

    let run_id2 = RunId::new(2);
    submit_and_tick(&mut runtime, run_id2)?;
    let payload = encode_drain_trace(run_id2, 2)?;
    let response = handle_drain_trace(&payload, &mut runtime);
    proptest::prop_assert_eq!(response, IpcResponse::TraceCount { count: 2 });
    Ok(())
}

#[test]
fn handle_drain_trace_invalid_payload_returns_bad_request() -> proptest::test_runner::TestCaseResult
{
    let mut runtime = make_runtime()?;
    let response = handle_drain_trace(b"not-a-valid-payload", &mut runtime);
    proptest::prop_assert_eq!(response, IpcResponse::BadRequest);
    Ok(())
}

#[test]
fn handle_drain_trace_nonexistent_run_returns_runtime_error()
-> proptest::test_runner::TestCaseResult {
    let mut runtime = make_runtime()?;
    let run_id = RunId::new(999);
    let payload = encode_drain_trace(run_id, 100)?;
    let response = handle_drain_trace(&payload, &mut runtime);
    match response {
        IpcResponse::RuntimeError { message } => {
            proptest::prop_assert!(
                message.contains("not found"),
                "expected 'not found' in '{message}'"
            );
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected RuntimeError, got {other:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn ipc_trace_event_kind_roundtrip_step_started() -> proptest::test_runner::TestCaseResult {
    roundtrip_ipc_trace_event_kind(IpcTraceEventKind::StepStarted {
        run: run_id(1),
        step: StepIdx::new(5),
    })?;
    Ok(())
}

#[test]
fn ipc_trace_event_kind_roundtrip_step_ended() -> proptest::test_runner::TestCaseResult {
    roundtrip_ipc_trace_event_kind(IpcTraceEventKind::StepEnded {
        run: run_id(2),
        step: StepIdx::new(3),
    })?;
    Ok(())
}

#[test]
fn ipc_trace_event_kind_roundtrip_slot_written() -> proptest::test_runner::TestCaseResult {
    roundtrip_ipc_trace_event_kind(IpcTraceEventKind::SlotWritten {
        run: run_id(4),
        slot: SlotIdx::ZERO,
        value: vec![1, 2, 3],
    })?;
    Ok(())
}

#[test]
fn ipc_trace_event_kind_roundtrip_action_scheduled() -> proptest::test_runner::TestCaseResult {
    roundtrip_ipc_trace_event_kind(IpcTraceEventKind::ActionScheduled {
        run: run_id(7),
        step: StepIdx::new(1),
    })?;
    Ok(())
}

#[test]
fn ipc_trace_event_kind_roundtrip_action_completed() -> proptest::test_runner::TestCaseResult {
    roundtrip_ipc_trace_event_kind(IpcTraceEventKind::ActionCompleted {
        run: run_id(8),
        step: StepIdx::new(2),
    })?;
    Ok(())
}

#[test]
fn ipc_trace_event_kind_roundtrip_action_failed() -> proptest::test_runner::TestCaseResult {
    roundtrip_ipc_trace_event_kind(IpcTraceEventKind::ActionFailed {
        run: run_id(9),
        step: StepIdx::new(3),
        code: vb_core::action::ActionFailureCode::Unknown,
    })?;
    Ok(())
}

#[test]
fn ipc_trace_event_kind_roundtrip_ask_answered() -> proptest::test_runner::TestCaseResult {
    roundtrip_ipc_trace_event_kind(IpcTraceEventKind::AskAnswered {
        run: run_id(10),
        step: StepIdx::new(4),
        slot: SlotIdx::ZERO,
    })?;
    Ok(())
}

#[test]
fn ipc_trace_event_kind_roundtrip_run_submitted() -> proptest::test_runner::TestCaseResult {
    roundtrip_ipc_trace_event_kind(IpcTraceEventKind::RunSubmitted { run: run_id(11) })?;
    Ok(())
}

#[test]
fn ipc_trace_event_kind_roundtrip_run_finished() -> proptest::test_runner::TestCaseResult {
    roundtrip_ipc_trace_event_kind(IpcTraceEventKind::RunFinished { run: run_id(12) })?;
    Ok(())
}

#[test]
fn ipc_trace_event_kind_roundtrip_run_failed() -> proptest::test_runner::TestCaseResult {
    roundtrip_ipc_trace_event_kind(IpcTraceEventKind::RunFailed { run: run_id(13) })?;
    Ok(())
}

#[test]
fn ipc_trace_event_kind_roundtrip_run_cancelled() -> proptest::test_runner::TestCaseResult {
    roundtrip_ipc_trace_event_kind(IpcTraceEventKind::RunCancelled { run: run_id(14) })?;
    Ok(())
}

fn numbered(events: Vec<TraceEvent>) -> Vec<(u64, TraceEvent)> {
    (0..).zip(events).collect()
}
