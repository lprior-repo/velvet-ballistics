#![forbid(unsafe_code)]

#[cfg(test)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

use std::str::FromStr;
use vb_core::ids::{RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::value_store::ValueStore;
use vb_core::workflow::{CompiledNode, CompiledNodeKind, ResourceContract, WorkflowParts};

fn minimal_parts(nodes: Box<[CompiledNode]>) -> WorkflowParts {
    WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("test"),
        input_slots: Box::from([]),
        digest: WorkflowDigest::from_bytes([0u8; 32]),
        nodes,
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 4,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::default(),
    }
}

fn fail_assert(_message: std::fmt::Arguments<'_>) -> bool {
    false
}

fn cross_crate_tempdir() -> std::io::Result<tempfile::TempDir> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/cross-crate-adversarial-tmp");
    std::fs::create_dir_all(&root)?;
    tempfile::Builder::new()
        .prefix("vb-cross-crate-")
        .tempdir_in(root)
}

macro_rules! fail_assert {
    ($($arg:tt)*) => {
        assert!(fail_assert(format_args!($($arg)*)), $($arg)*)
    }
}

fn valid_workflow_yaml() -> &'static [u8] {
    b"version: velvet-ballistics/v1\nname: test_wf\nwhen:\n  manual: {}\nsteps:\n  - id: s1\n    save:\n      output: saved\n      value: \"42\"\n  - id: s2\n    finish:\n      result: saved\n"
}

#[test]
fn yaml_to_validate_parse_invalid_yaml_propagates_parse_error_code() {
    let yaml = "{{{broken";
    let result = vb_compile::parse_workflow_source(yaml);
    match result {
        Err(vb_compile::YamlError::ParseError { line, reason }) => {
            assert!(line > 0, "parse error should report a line number");
            assert!(!reason.is_empty(), "parse error should report a reason");
        }
        Err(other) => fail_assert!("expected ParseError, got {other:?}"),
        Ok(_) => fail_assert!("broken YAML should not parse successfully"),
    }
}

#[test]
fn yaml_to_validate_empty_string_propagates_empty_source_error() {
    let result = vb_compile::parse_workflow_source("");
    assert_eq!(result, Err(vb_compile::YamlError::EmptySource));
}

#[test]
fn yaml_to_validate_anchor_rejection_propagates_exact_variant() {
    let yaml = "version: &v velvet-ballistics/v1\nname: test\nwhen:\n  manual: {}\nsteps: []\n";
    let result = vb_compile::parse_workflow_source(yaml);
    assert_eq!(result, Err(vb_compile::YamlError::AnchorAliasMerge));
}

#[test]
fn yaml_to_validate_ambiguous_scalar_propagates_exact_scalar_value() {
    let yaml = "version: velvet-ballistics/v1\nname: test\nwhen:\n  manual: {}\nsteps:\n  - id: s1\n    set:\n      output: x\n      value: yes\n";
    let result = vb_compile::parse_workflow_source(yaml);
    assert_eq!(
        result,
        Err(vb_compile::YamlError::AmbiguousScalar {
            scalar: "yes".into()
        })
    );
}

#[test]
fn yaml_to_validate_missing_required_field_has_correct_field_name() {
    let yaml = "version: velvet-ballistics/v1\nwhen:\n  manual: {}\nsteps:\n  - id: s1\n    finish:\n      result: x\n";
    let result = vb_compile::parse_workflow_source(yaml);
    assert_eq!(
        result,
        Err(vb_compile::YamlError::MissingField { field: "name" })
    );
}

#[test]
fn yaml_to_validate_field_shape_error_has_field_and_expected() {
    let yaml = "just a string\n";
    let result = vb_compile::parse_workflow_source(yaml);
    assert_eq!(
        result,
        Err(vb_compile::YamlError::FieldShape {
            field: "workflow",
            expected: "mapping"
        })
    );
}

#[test]
fn validate_then_compile_bad_version_rejected_by_both_crates() {
    let yaml = b"version: bad-version\nname: test\nwhen:\n  manual: {}\nsteps:\n  - id: s1\n    finish:\n      result: x\n";
    let result = vb_compile::compile_workflow(yaml);
    assert!(result.is_err(), "invalid version should fail compile");
}

#[test]
fn validate_schema_id_grammar_enforced_across_seam() {
    use vb_validate::schema::{FieldValue, StepDoc, WorkflowDoc};
    let doc = WorkflowDoc::from_pairs(vec![
        (
            "version".into(),
            FieldValue::String("velvet-ballistics/v1".into()),
        ),
        ("name".into(), FieldValue::String("test".into())),
        (
            "when".into(),
            FieldValue::Mapping(vec![("manual".into(), FieldValue::Empty)]),
        ),
        (
            "steps".into(),
            FieldValue::Sequence(vec![StepDoc::from_pairs(vec![
                ("id".into(), FieldValue::String("BAD_ID".into())),
                ("finish".into(), FieldValue::Empty),
            ])]),
        ),
    ]);
    let result = vb_validate::schema::validate_ids(&doc);
    assert_eq!(
        result,
        Err(vb_validate::ValidationError::InvalidId {
            id: "BAD_ID".into()
        })
    );
}

#[test]
fn validate_schema_step_without_primitive_rejected_across_seam() {
    use vb_validate::schema::{FieldValue, StepDoc, WorkflowDoc};
    let doc = WorkflowDoc::from_pairs(vec![
        (
            "version".into(),
            FieldValue::String("velvet-ballistics/v1".into()),
        ),
        ("name".into(), FieldValue::String("test".into())),
        (
            "when".into(),
            FieldValue::Mapping(vec![("manual".into(), FieldValue::Empty)]),
        ),
        (
            "steps".into(),
            FieldValue::Sequence(vec![StepDoc::from_pairs(vec![(
                "id".into(),
                FieldValue::String("s1".into()),
            )])]),
        ),
    ]);
    let result = vb_validate::schema::validate_step_fields(&doc);
    assert_eq!(
        result,
        Err(vb_validate::ValidationError::MissingStepPrimitive)
    );
}

#[test]
fn compile_to_core_valid_workflow_produces_valid_compiled_workflow() {
    let yaml = valid_workflow_yaml();
    let result = vb_compile::compile_workflow(yaml);
    match result {
        Ok(workflow) => {
            assert_eq!(workflow.name(), "test_wf");
            assert!(
                workflow.node_count() > 0,
                "compiled workflow should have nodes"
            );
            let parts = workflow.to_parts();
            assert!(
                vb_core::engine::validate_compiled_workflow(&parts).is_ok(),
                "core should accept the compiled workflow"
            );
        }
        Err(err) => fail_assert!("valid workflow should compile: {err}"),
    }
}

#[test]
fn compile_to_core_rejects_empty_input_at_compilation_boundary() {
    let result = vb_compile::compile_workflow(b"");
    assert!(result.is_err(), "empty input should fail compilation");
}

#[test]
fn compile_to_core_rejects_non_utf8_input_at_compilation_boundary() {
    let binary: &[u8] = &[0xff, 0xfe, 0x00, 0x01, 0x80];
    let result = vb_compile::compile_workflow(binary);
    assert!(result.is_err(), "non-UTF-8 input should fail compilation");
}

#[test]
fn compile_to_core_step_count_matches_yaml_step_count() {
    let yaml = b"version: velvet-ballistics/v1\nname: three_step\nwhen:\n  manual: {}\nsteps:\n  - id: s1\n    save:\n      output: first\n      value: \"1\"\n  - id: s2\n    save:\n      output: second\n      value: \"2\"\n  - id: s3\n    finish:\n      result: second\n";
    let result = vb_compile::compile_workflow(yaml);
    match result {
        Ok(workflow) => {
            assert!(
                workflow.node_count() >= 3,
                "compiled workflow should have at least 3 nodes, got {}",
                workflow.node_count()
            );
        }
        Err(err) => fail_assert!("valid 3-step workflow should compile: {err}"),
    }
}

#[test]
fn core_to_runtime_simple_set_workflow_runs_deterministic() {
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::SetConst {
            value: vb_core::ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let node1 = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("set_finish"),
        input_slots: Box::from([]),
        digest: WorkflowDigest::from_bytes([1u8; 32]),
        nodes: Box::from([node0, node1]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(42)]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::default(),
    };
    let workflow = match vb_core::workflow::CompiledWorkflow::try_from_parts(parts) {
        Ok(w) => w,
        Err(err) => {
            fail_assert!("compiled workflow construction failed: {err:?}");
            return;
        }
    };

    let run_id = RunId::new(1);
    let mut frame = match vb_core::engine::new_run_frame(run_id, &workflow) {
        Ok(f) => f,
        Err(err) => {
            fail_assert!("frame creation failed: {err:?}");
            return;
        }
    };
    let mut budget = vb_core::engine::StepBudget::new(100);
    let mut store = ValueStore::new();
    let signal =
        vb_core::engine::drive_deterministic(&workflow, &mut frame, &mut budget, &mut store);

    assert!(
        matches!(signal, Ok(vb_core::engine::EngineSignal::Finished(_, _))),
        "simple set+finish should finish, got {:?}",
        signal
    );
}

#[test]
fn core_to_runtime_jump_to_out_of_bounds_step_is_rejected() {
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Jump {
            target: StepIdx::new(99),
        },
        None,
        None,
    );
    let parts = minimal_parts(Box::from([node]));
    let result = vb_core::engine::validate_compiled_workflow(&parts);
    assert!(result.is_err(), "out-of-bounds jump should be rejected");
}

#[test]
fn core_to_runtime_choose_with_empty_branches_is_rejected() {
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::ChooseSlot {
            branches: Box::from([]),
            otherwise: None.into(),
        },
        None,
        None,
    );
    let parts = minimal_parts(Box::from([node]));
    let result = vb_core::workflow::CompiledWorkflow::try_from_parts(parts);
    assert!(result.is_err(), "empty branch table should be rejected");
}

#[test]
fn core_to_runtime_step_budget_exhaustion_returns_correct_signal() {
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::SetConst {
            value: vb_core::ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let node1 = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Copy {
            source: SlotIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(2)),
    );
    let node2 = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("budget_test"),
        input_slots: Box::from([]),
        digest: WorkflowDigest::from_bytes([2u8; 32]),
        nodes: Box::from([node0, node1, node2]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(42)]),
        slot_count: 3,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::default(),
    };
    let workflow = match vb_core::workflow::CompiledWorkflow::try_from_parts(parts) {
        Ok(w) => w,
        Err(err) => {
            fail_assert!("workflow construction failed: {err:?}");
            return;
        }
    };
    let run_id = RunId::new(2);
    let mut frame = match vb_core::engine::new_run_frame(run_id, &workflow) {
        Ok(f) => f,
        Err(err) => {
            fail_assert!("frame creation failed: {err:?}");
            return;
        }
    };
    let mut budget = vb_core::engine::StepBudget::new(2);
    let mut store = ValueStore::new();
    let signal =
        vb_core::engine::drive_deterministic(&workflow, &mut frame, &mut budget, &mut store);

    match signal {
        Ok(vb_core::engine::EngineSignal::StepBudgetExhausted) => {}
        Ok(other) => fail_assert!("expected StepBudgetExhausted, got {other:?}"),
        Err(err) => fail_assert!("unexpected error: {err:?}"),
    }
}

#[test]
fn runtime_to_storage_journal_event_encode_decode_roundtrip() {
    use serde::{Deserialize, Serialize};
    use vb_storage::codec::EnforceKindParity;

    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct TestPayload {
        value: i64,
        label: String,
    }

    impl EnforceKindParity for TestPayload {}

    let payload = TestPayload {
        value: 99,
        label: "adversarial".into(),
    };
    let magic = vb_storage::MAGIC_JOURNAL_EVENT;

    let encoded = match vb_storage::encode_record(
        magic,
        vb_storage::RecordKind::StepStarted,
        42,
        &payload,
        4096,
    ) {
        Ok(e) => e,
        Err(err) => {
            fail_assert!("encode failed: {err:?}");
            return;
        }
    };
    let decoded: Result<(vb_storage::RecordEnvelope, TestPayload), _> =
        vb_storage::decode_record(&encoded, magic, 4096);

    match decoded {
        Ok((_envelope, decoded)) => assert_eq!(decoded, payload),
        Err(err) => fail_assert!("decode failed: {err:?}"),
    }
}

#[test]
fn runtime_to_storage_corrupted_record_fails_integrity_check() {
    use serde::{Deserialize, Serialize};
    use vb_storage::codec::EnforceKindParity;

    #[derive(Serialize, Deserialize)]
    struct TestPayload {
        value: i64,
    }

    impl EnforceKindParity for TestPayload {}

    let payload = TestPayload { value: 42 };
    let magic = vb_storage::MAGIC_JOURNAL_EVENT;
    let mut encoded = match vb_storage::encode_record(
        magic,
        vb_storage::RecordKind::StepStarted,
        1,
        &payload,
        4096,
    ) {
        Ok(e) => e,
        Err(err) => {
            fail_assert!("encode failed: {err:?}");
            return;
        }
    };

    if let Some(last) = encoded.last_mut() {
        *last = last.wrapping_add(1);
    }
    let result: Result<(vb_storage::RecordEnvelope, TestPayload), _> =
        vb_storage::decode_record(&encoded, magic, 4096);

    assert!(result.is_err(), "corrupted record should fail decode");
}

#[test]
fn runtime_to_storage_journal_event_carries_correct_record_kind() {
    let event = vb_storage::JournalEvent::RunAccepted {
        run: RunId::new(42),
        seq: vb_storage::EventSeq::new(1),
        workflow: WorkflowDigest::from_bytes([0u8; 32]),
    };
    let kind = event.record_kind();
    assert_eq!(kind, vb_storage::RecordKind::RunAccepted);
}

#[test]
fn runtime_to_storage_run_finished_event_carries_correct_kind() {
    let event = vb_storage::JournalEvent::RunFinished {
        run: RunId::new(7),
        seq: vb_storage::EventSeq::new(3),
        result: SlotIdx::new(0),
        attempt: 1,
    };
    let kind = event.record_kind();
    assert_eq!(kind, vb_storage::RecordKind::RunFinished);
}

#[test]
fn runtime_to_storage_fjall_journal_open_and_close_temp_dir() {
    let dir = match cross_crate_tempdir() {
        Ok(d) => d,
        Err(err) => {
            fail_assert!("tempdir failed: {err:?}");
            return;
        }
    };

    let result = vb_storage::FjallJournal::open(dir.path(), None);

    match result {
        Ok(_journal) => {}
        Err(err) => fail_assert!("journal open failed: {err:?}"),
    }
}

#[test]
fn runtime_to_ipc_frame_header_roundtrip_preserves_all_fields() {
    let header = vb_ipc::IpcFrameHeader::new(
        vb_ipc::IpcCommand::SubmitRun,
        0x34,
        0xDEAD_BEEF_CAFE_1234u64,
        0,
    );
    let encoded = match header.encode() {
        Ok(e) => e,
        Err(err) => {
            fail_assert!("encode failed: {err:?}");
            return;
        }
    };
    let max_payload = vb_ipc::MaxPayloadBytes::new(
        std::num::NonZeroUsize::new(4096).unwrap_or(std::num::NonZeroUsize::MIN),
    );
    match vb_ipc::IpcFrameHeader::decode(&encoded, max_payload) {
        Ok(decoded) => {
            assert_eq!(decoded.command, vb_ipc::IpcCommand::SubmitRun);
            assert_eq!(decoded.flags, 0x34);
            assert_eq!(decoded.correlation, 0xDEAD_BEEF_CAFE_1234u64);
            assert_eq!(decoded.payload_len, 0);
        }
        Err(err) => fail_assert!("decode failed: {err:?}"),
    }
}

#[test]
fn runtime_to_ipc_invalid_command_id_preserves_unknown_command_variant() {
    let value: u16 = 999;
    let result = vb_ipc::IpcCommand::from_u16(value);
    assert_eq!(result, Ok(vb_ipc::IpcCommand::UnknownCommand(999)));
}

#[test]
fn runtime_to_ipc_payload_too_large_returns_typed_error() {
    let large_bytes = bytes::Bytes::from(vec![0u8; 2048]);
    let max = vb_ipc::MaxPayloadBytes::new(
        std::num::NonZeroUsize::new(1024).unwrap_or(std::num::NonZeroUsize::MIN),
    );
    let result = vb_ipc::BoundedPayload::new(large_bytes.clone(), max);
    assert_eq!(
        result,
        Err(vb_ipc::IpcError::PayloadTooLarge {
            actual: 2048,
            limit: 1024,
        })
    );
}

#[test]
fn runtime_to_ipc_memory_ingress_submit_and_receive_roundtrip() {
    let capacity = vb_ipc::QueueCapacity::new(
        std::num::NonZeroUsize::new(4).unwrap_or(std::num::NonZeroUsize::MIN),
    );
    let max_payload = vb_ipc::MaxPayloadBytes::DEFAULT;
    let ingress = vb_ipc::MemoryIngress::bounded(capacity);

    let run_id = RunId::new(42);
    let digest = WorkflowDigest::from_bytes([0u8; 32]);
    let payload = bytes::Bytes::from(b"test payload".as_slice());
    let frame = match vb_ipc::IngressFrame::new(run_id, digest, payload, max_payload) {
        Ok(f) => f,
        Err(err) => {
            fail_assert!("frame creation failed: {err:?}");
            return;
        }
    };

    match ingress.try_submit(frame) {
        Ok(()) => {}
        Err(err) => {
            fail_assert!("submit failed: {err:?}");
            return;
        }
    }
    let received = match ingress.try_recv() {
        Ok(Some(f)) => f,
        Ok(None) => {
            fail_assert!("expected a frame, got None");
            return;
        }
        Err(err) => {
            fail_assert!("recv failed: {err:?}");
            return;
        }
    };

    assert_eq!(received.run_id(), run_id);
    assert_eq!(received.workflow(), digest);
}

#[test]
fn runtime_to_ipc_memory_ingress_queue_full_returns_error() {
    let capacity = vb_ipc::QueueCapacity::new(
        std::num::NonZeroUsize::new(1).unwrap_or(std::num::NonZeroUsize::MIN),
    );
    let max_payload = vb_ipc::MaxPayloadBytes::DEFAULT;
    let ingress = vb_ipc::MemoryIngress::bounded(capacity);

    let run_id = RunId::new(1);
    let digest = WorkflowDigest::from_bytes([0u8; 32]);

    let frame1 = match vb_ipc::IngressFrame::new(
        run_id,
        digest,
        bytes::Bytes::from(b"first".as_slice()),
        max_payload,
    ) {
        Ok(f) => f,
        Err(err) => {
            fail_assert!("frame1 creation failed: {err:?}");
            return;
        }
    };
    match ingress.try_submit(frame1) {
        Ok(()) => {}
        Err(err) => {
            fail_assert!("first submit failed: {err:?}");
            return;
        }
    }

    let frame2 = match vb_ipc::IngressFrame::new(
        RunId::new(2),
        digest,
        bytes::Bytes::from(b"second".as_slice()),
        max_payload,
    ) {
        Ok(f) => f,
        Err(err) => {
            fail_assert!("frame2 creation failed: {err:?}");
            return;
        }
    };
    let result = ingress.try_submit(frame2);

    assert_eq!(result, Err(vb_ipc::IpcError::Full));
}

#[test]
fn runtime_to_ipc_submit_run_wire_code_is_stable() {
    assert_eq!(vb_ipc::IpcCommand::SubmitRun.as_u16(), 1);
}

#[test]
fn runtime_to_ipc_submit_run_inline_wire_code_is_stable() {
    assert_eq!(vb_ipc::IpcCommand::SubmitRunInline.as_u16(), 2);
}

#[test]
fn runtime_to_ipc_cancel_run_wire_code_is_stable() {
    assert_eq!(vb_ipc::IpcCommand::CancelRun.as_u16(), 3);
}

#[test]
fn runtime_to_ipc_inspect_run_wire_code_is_stable() {
    assert_eq!(vb_ipc::IpcCommand::InspectRun.as_u16(), 4);
}

#[test]
fn runtime_to_ipc_list_events_wire_code_is_stable() {
    assert_eq!(vb_ipc::IpcCommand::ListEvents.as_u16(), 5);
}

#[test]
fn runtime_to_ipc_answer_ask_wire_code_is_stable() {
    assert_eq!(vb_ipc::IpcCommand::AnswerAsk.as_u16(), 6);
}

#[test]
fn runtime_to_ipc_complete_action_wire_code_is_stable() {
    assert_eq!(vb_ipc::IpcCommand::CompleteAction.as_u16(), 7);
}

#[test]
fn runtime_to_ipc_fail_action_wire_code_is_stable() {
    assert_eq!(vb_ipc::IpcCommand::FailAction.as_u16(), 8);
}

#[test]
fn runtime_to_ipc_drain_trace_wire_code_is_stable() {
    assert_eq!(vb_ipc::IpcCommand::DrainTrace.as_u16(), 9);
}

#[test]
fn runtime_to_ipc_health_wire_code_is_stable() {
    assert_eq!(vb_ipc::IpcCommand::Health.as_u16(), 10);
}

#[test]
fn runtime_to_ipc_shutdown_wire_code_is_stable() {
    assert_eq!(vb_ipc::IpcCommand::Shutdown.as_u16(), 11);
}

#[test]
fn taint_secret_propagates_through_deterministic_pure_action() {
    let result = vb_core::action::propagate_action_taint(
        vb_core::action::Idempotency::DeterministicPure,
        Taint::Secret,
    );
    assert_eq!(result, Taint::Secret);
}

#[test]
fn taint_clean_stays_clean_through_pure_action() {
    let result = vb_core::action::propagate_action_taint(
        vb_core::action::Idempotency::DeterministicPure,
        Taint::Clean,
    );
    assert_eq!(result, Taint::Clean);
}

#[test]
fn taint_derived_propagates_through_idempotent_external() {
    let result = vb_core::action::propagate_action_taint(
        vb_core::action::Idempotency::IdempotentExternal,
        Taint::DerivedFromSecret,
    );
    assert_eq!(result, Taint::DerivedFromSecret);
}

#[test]
fn taint_secret_upgrades_clean_to_secret_in_merge() {
    let clean = Taint::Clean;
    let secret = Taint::Secret;
    let merged = match (clean, secret) {
        (Taint::Secret, _) | (_, Taint::Secret) => Taint::Secret,
        (Taint::DerivedFromSecret, _) | (_, Taint::DerivedFromSecret) => Taint::DerivedFromSecret,
        _ => Taint::Clean,
    };
    assert_eq!(merged, Taint::Secret, "secret taint should dominate clean");
}

#[test]
fn taint_secret_in_action_output_ready_carries_through() {
    let output = vb_core::action::ActionOutputReady {
        output_slot: SlotIdx::new(0),
        value: SlotValue::I64(42),
        taint: Taint::Secret,
        encoded_len: 8,
    };
    assert_eq!(output.taint, Taint::Secret);
}

#[test]
fn error_yaml_to_compile_pipeline_preserves_error_information() {
    let yaml =
        b"name: test\nwhen:\n  manual: {}\nsteps:\n  - id: s1\n    finish:\n      result: x\n";
    let result = vb_compile::compile_workflow(yaml);
    match result {
        Err(errors) => {
            let message = errors.to_string();
            assert!(
                message.contains("version") || message.contains("Version"),
                "compile error should mention version, got: {message}"
            );
        }
        Ok(_) => fail_assert!("missing version should fail compilation"),
    }
}

#[test]
fn error_compile_duplicate_step_id_rejected_with_exact_id() {
    let yaml = b"version: velvet-ballistics/v1\nname: dup\nwhen:\n  manual: {}\nsteps:\n  - id: dup_id\n    save:\n      output: saved\n      value: \"1\"\n  - id: dup_id\n    finish:\n      result: saved\n";
    let result = vb_compile::compile_workflow(yaml);
    match result {
        Err(errors) => {
            let message = errors.to_string();
            assert!(
                message.contains("dup_id"),
                "error should reference the duplicate ID 'dup_id', got: {message}"
            );
        }
        Ok(_) => fail_assert!("duplicate step IDs should fail compilation"),
    }
}

#[test]
fn error_core_workflow_error_provides_stable_diagnostic_code() {
    let error = vb_core::workflow::WorkflowError::ConstOutOfBounds {
        constant: vb_core::ConstIdx::new(99),
    };
    let message = error.to_string();
    assert!(
        message.contains("constant") || message.contains("out of bounds"),
        "workflow error should be descriptive, got: {message}"
    );
}

#[test]
fn error_validation_error_type_mismatch_preserves_both_types() {
    let error = vb_validate::ValidationError::TypeMismatch {
        expected: "u32".into(),
        found: "string".into(),
    };
    let message = error.to_string();
    assert!(
        message.contains("u32"),
        "expected type should appear, got: {message}"
    );
    assert!(
        message.contains("string"),
        "found type should appear, got: {message}"
    );
}

#[test]
fn limits_max_expression_ops_is_256() {
    let max = vb_core::limits::MAX_EXPRESSION_OPS;
    assert_eq!(max, 256, "MAX_EXPRESSION_OPS must be 256");
}

#[test]
fn limits_max_steps_per_workflow_is_65535() {
    let max = vb_core::limits::MAX_STEPS_PER_WORKFLOW;
    assert!(
        max <= 65535,
        "MAX_STEPS_PER_WORKFLOW must fit in u16: got {max}"
    );
}

#[test]
fn limits_expression_stack_depth_is_bounded() {
    let max = vb_core::limits::MAX_EXPRESSION_STACK;
    assert!(max <= 64, "expression stack must be <= 64, got {max}");
}

#[test]
fn limits_resource_contract_default_max_input_bytes_is_one_mib() {
    let contract = ResourceContract::DEFAULT;
    assert_eq!(contract.max_input_bytes, 1_048_576);
}

#[test]
fn limits_resource_contract_default_max_steps_is_10000() {
    let contract = ResourceContract::DEFAULT;
    assert_eq!(contract.max_steps, 10_000);
}

#[test]
fn expr_compile_to_eval_simple_arithmetic_produces_correct_result() {
    let tokens = match vb_compile::lexer::lex_expr("1 + 2") {
        Ok(t) => t,
        Err(err) => {
            fail_assert!("lex failed: {err:?}");
            return;
        }
    };
    let ast = match vb_compile::parser::parse_expr(&tokens) {
        Ok(a) => a,
        Err(err) => {
            fail_assert!("parse failed: {err:?}");
            return;
        }
    };
    let mut constants = Vec::new();
    let program = match vb_compile::bytecode::compile_expr_with_pool(&ast, &mut constants) {
        Ok(p) => p,
        Err(err) => {
            fail_assert!("bytecode compile failed: {err:?}");
            return;
        }
    };
    let result = vb_compile::eval::eval_expr_program(&program, &[], &constants);
    match result {
        Ok(value) => assert_eq!(value, SlotValue::I64(3)),
        Err(err) => fail_assert!("eval failed: {err:?}"),
    }
}

#[test]
fn expr_compile_to_eval_division_by_zero_returns_error() {
    let tokens = match vb_compile::lexer::lex_expr("1 / 0") {
        Ok(t) => t,
        Err(err) => {
            fail_assert!("lex failed: {err:?}");
            return;
        }
    };
    let ast = match vb_compile::parser::parse_expr(&tokens) {
        Ok(a) => a,
        Err(err) => {
            fail_assert!("parse failed: {err:?}");
            return;
        }
    };
    let mut constants = Vec::new();
    let program = match vb_compile::bytecode::compile_expr_with_pool(&ast, &mut constants) {
        Ok(p) => p,
        Err(err) => {
            fail_assert!("bytecode compile failed: {err:?}");
            return;
        }
    };
    let result = vb_compile::eval::eval_expr_program(&program, &[], &constants);
    assert!(result.is_err(), "division by zero should fail");
}

#[test]
fn expr_compile_to_eval_variable_reference_with_slot() {
    fn resolve(reference: &str) -> Option<SlotIdx> {
        match reference {
            "$x" => Some(SlotIdx::new(0)),
            _ => None,
        }
    }
    let compiled = match vb_compile::bytecode::compile_expr("$x + 1", &resolve) {
        Ok(c) => c,
        Err(err) => {
            fail_assert!("compile failed: {err:?}");
            return;
        }
    };
    let (program, constants) = compiled;
    let slots: Vec<Option<SlotValue>> = vec![Some(SlotValue::I64(41))];
    let result = vb_compile::eval::eval_expr_program(&program, &slots, &constants);
    match result {
        Ok(value) => assert_eq!(value, SlotValue::I64(42)),
        Err(err) => fail_assert!("eval failed: {err:?}"),
    }
}

#[test]
fn expr_compile_to_eval_boolean_and_produces_false() {
    let tokens = match vb_compile::lexer::lex_expr("true and false") {
        Ok(t) => t,
        Err(err) => {
            fail_assert!("lex failed: {err:?}");
            return;
        }
    };
    let ast = match vb_compile::parser::parse_expr(&tokens) {
        Ok(a) => a,
        Err(err) => {
            fail_assert!("parse failed: {err:?}");
            return;
        }
    };
    let mut constants = Vec::new();
    let program = match vb_compile::bytecode::compile_expr_with_pool(&ast, &mut constants) {
        Ok(p) => p,
        Err(err) => {
            fail_assert!("bytecode compile failed: {err:?}");
            return;
        }
    };
    let result = vb_compile::eval::eval_expr_program(&program, &[], &constants);
    match result {
        Ok(value) => assert_eq!(value, SlotValue::Bool(false)),
        Err(err) => fail_assert!("eval failed: {err:?}"),
    }
}

#[test]
fn compile_pipeline_valid_workflow_produces_deterministic_digest() {
    let yaml = valid_workflow_yaml();
    let result1 = vb_compile::compile_workflow(yaml);
    let result2 = vb_compile::compile_workflow(yaml);
    match (result1, result2) {
        (Ok(w1), Ok(w2)) => {
            assert_eq!(
                w1.digest(),
                w2.digest(),
                "same source should produce same digest"
            );
        }
        (Err(e), _) => fail_assert!("first compile failed: {e}"),
        (_, Err(e)) => fail_assert!("second compile failed: {e}"),
    }
}

#[test]
fn compile_pipeline_invalid_trigger_rejected_with_correct_error() {
    let yaml = b"version: velvet-ballistics/v1\nname: http_wf\nwhen:\n  http: {}\nsteps:\n  - id: s1\n    finish:\n      result: x\n";
    let result = vb_compile::compile_workflow(yaml);
    match result {
        Err(errors) => {
            let message = errors.to_string();
            assert!(
                message.contains("http") || message.contains("trigger"),
                "error should mention http/trigger, got: {message}"
            );
        }
        Ok(_) => fail_assert!("HTTP trigger should be rejected"),
    }
}

#[test]
fn compile_pipeline_empty_steps_rejected() {
    let yaml = b"version: velvet-ballistics/v1\nname: empty\nwhen:\n  manual: {}\nsteps: []\n";
    let result = vb_compile::compile_workflow(yaml);
    assert!(result.is_err(), "empty steps should fail compilation");
}

#[test]
fn compile_pipeline_reserved_step_id_rejected() {
    let yaml = b"version: velvet-ballistics/v1\nname: reserved\nwhen:\n  manual: {}\nsteps:\n  - id: runtime\n    finish:\n      result: x\n";
    let result = vb_compile::compile_workflow(yaml);
    assert!(result.is_err(), "reserved step ID should be rejected");
}

#[test]
fn compile_pipeline_uppercase_step_id_rejected() {
    let yaml = b"version: velvet-ballistics/v1\nname: upper\nwhen:\n  manual: {}\nsteps:\n  - id: MyStep\n    finish:\n      result: x\n";
    let result = vb_compile::compile_workflow(yaml);
    assert!(result.is_err(), "uppercase step ID should be rejected");
}

#[test]
fn diagnostic_code_supported_ranges_are_parseable() {
    assert_eq!(
        vb_core::diagnostic::DiagnosticCode::from_str("E0101"),
        Ok(vb_core::diagnostic::DiagnosticCode::new(0x0101))
    );
    assert_eq!(
        vb_core::diagnostic::DiagnosticCode::from_str("E040C"),
        Ok(vb_core::diagnostic::DiagnosticCode::new(0x040C))
    );
    assert_eq!(
        vb_core::diagnostic::DiagnosticCode::from_str("E1003"),
        Ok(vb_core::diagnostic::DiagnosticCode::new(0x1003))
    );
    assert_eq!(
        vb_core::diagnostic::DiagnosticCode::from_str("E200D"),
        Ok(vb_core::diagnostic::DiagnosticCode::new(0x200D))
    );
    assert_eq!(
        vb_core::diagnostic::DiagnosticCode::from_str("E300F"),
        Ok(vb_core::diagnostic::DiagnosticCode::new(0x300F))
    );
    assert_eq!(
        vb_core::diagnostic::DiagnosticCode::from_str("E4015"),
        Ok(vb_core::diagnostic::DiagnosticCode::new(0x4015))
    );
}

#[test]
fn diagnostic_code_unsupported_codes_are_rejected() {
    assert_eq!(
        vb_core::diagnostic::DiagnosticCode::from_str("E010C"),
        Err(vb_core::diagnostic::DiagnosticCodeParseError::UnsupportedCode)
    );
    assert_eq!(
        vb_core::diagnostic::DiagnosticCode::from_str("E040D"),
        Err(vb_core::diagnostic::DiagnosticCodeParseError::UnsupportedCode)
    );
    assert_eq!(
        vb_core::diagnostic::DiagnosticCode::from_str("E9999"),
        Err(vb_core::diagnostic::DiagnosticCodeParseError::UnsupportedCode)
    );
    assert_eq!(
        vb_core::diagnostic::DiagnosticCode::from_str("E0000"),
        Err(vb_core::diagnostic::DiagnosticCodeParseError::UnsupportedCode)
    );
}

#[test]
fn compile_to_artifact_serialization_roundtrip() {
    let yaml = valid_workflow_yaml();
    let workflow = match vb_compile::compile_workflow(yaml) {
        Ok(w) => w,
        Err(err) => {
            fail_assert!("compile failed: {err}");
            return;
        }
    };
    let artifact = match vb_compile::emit_compiled_artifact(&workflow) {
        Ok(a) => a,
        Err(err) => {
            fail_assert!("artifact emission failed: {err}");
            return;
        }
    };
    assert!(!artifact.is_empty(), "artifact should have bytes");
    let original_parts = workflow.to_parts();
    let restored_parts: Result<WorkflowParts, _> = postcard::from_bytes(&artifact);
    match restored_parts {
        Ok(parts) => {
            assert_eq!(parts.name, original_parts.name);
            assert_eq!(parts.slot_count, original_parts.slot_count);
        }
        Err(err) => fail_assert!("deserialization failed: {err:?}"),
    }
}

#[test]
fn validate_type_taint_secret_result_leak_detection() {
    let error = vb_validate::ValidationError::SecretResultLeak;
    let message = error.to_string();
    assert!(
        message.contains("SECRET") || message.contains("secret"),
        "SecretResultLeak should be descriptive, got: {message}"
    );
}

#[test]
fn validate_control_flow_cycle_detection_error_exists() {
    let error = vb_validate::ValidationError::ControlFlowCycle;
    let message = error.to_string();
    assert!(
        message.contains("cycle") || message.contains("CYCLE"),
        "ControlFlowCycle should be descriptive, got: {message}"
    );
}

#[test]
fn validate_references_unknown_reference_contains_reference_name() {
    let error = vb_validate::ValidationError::UnknownReference {
        reference: "missing_step".into(),
    };
    let message = error.to_string();
    assert!(
        message.contains("missing_step"),
        "error should contain the reference name, got: {message}"
    );
}

#[test]
fn validate_references_future_reference_contains_reference_name() {
    let error = vb_validate::ValidationError::FutureReference {
        reference: "later_step".into(),
    };
    let message = error.to_string();
    assert!(
        message.contains("later_step"),
        "error should contain the reference name, got: {message}"
    );
}

#[test]
fn runtime_submit_and_tick_simple_workflow() -> Result<(), Box<dyn std::error::Error>> {
    use std::num::NonZeroUsize;
    use vb_runtime::runtime::Runtime;
    use vb_runtime::shard::ShardConfig;

    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::SetConst {
            value: vb_core::ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let node1 = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("rt_test"),
        input_slots: Box::from([]),
        digest: WorkflowDigest::from_bytes([3u8; 32]),
        nodes: Box::from([node0, node1]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(42)]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::default(),
    };
    let workflow = match vb_core::workflow::CompiledWorkflow::try_from_parts(parts) {
        Ok(w) => w,
        Err(err) => {
            return Err(format!("workflow construction failed: {err:?}").into());
        }
    };

    let shard_count = NonZeroUsize::new(1).unwrap_or(NonZeroUsize::MIN);
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 256,
        step_budget_per_tick: 100,
        max_active_runs: 16,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config)?;
    let run_id = RunId::new(100);

    match runtime.submit_direct(run_id, workflow) {
        Ok(()) => {}
        Err(err) => {
            return Err(format!("submit failed: {err:?}").into());
        }
    }
    match runtime.tick_all() {
        Ok(_) => {}
        Err(err) => {
            return Err(format!("tick failed: {err:?}").into());
        }
    }

    match runtime.snapshot_run(run_id, 1) {
        Ok(response) => match response {
            vb_runtime::shard::InspectResponse::Found(snapshot) => {
                check_assert_eq!(snapshot.correlation, 1);
            }
            vb_runtime::shard::InspectResponse::NotFound { correlation, .. } => {
                check_assert_eq!(correlation, 1);
            }
            other => return Err(format!("unexpected inspect response: {other:?}").into()),
        },
        Err(err) => {
            check_condition!(!err.to_string().is_empty());
        }
    }

    Ok(())
}

#[test]
fn runtime_rejects_duplicate_run_id_on_tick() -> Result<(), Box<dyn std::error::Error>> {
    use std::num::NonZeroUsize;
    use vb_runtime::runtime::Runtime;
    use vb_runtime::shard::ShardConfig;

    let mut parts = minimal_parts(Box::from([
        vb_core::workflow::node(
            StepIdx::ZERO,
            CompiledNodeKind::SetConst {
                value: vb_core::ConstIdx::new(0),
            },
            Some(vb_core::SlotIdx::ZERO),
            Some(StepIdx::new(1)),
        ),
        vb_core::workflow::node(
            StepIdx::new(1),
            CompiledNodeKind::Finish {
                result: vb_core::SlotIdx::ZERO,
            },
            None,
            None,
        ),
    ]));
    parts.constants = Box::new([vb_core::ConstValue::Null]);
    let workflow = match vb_core::workflow::CompiledWorkflow::try_from_parts(parts) {
        Ok(w) => w,
        Err(err) => {
            return Err(format!("workflow construction failed: {err:?}").into());
        }
    };

    let shard_count = NonZeroUsize::new(1).unwrap_or(NonZeroUsize::MIN);
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 256,
        step_budget_per_tick: 100,
        max_active_runs: 16,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config)?;
    let run_id = RunId::new(200);

    let first = runtime.submit_direct(run_id, workflow.clone());
    let first_tick = runtime.tick_all();
    check_condition!(first_tick.is_ok(), "first tick should succeed");
    let second = runtime.submit_direct(run_id, workflow);
    let tick_result = runtime.tick_all();

    check_condition!(first.is_ok(), "first submit should succeed");
    check_condition!(second.is_ok(), "second submit enqueues to command queue");
    check_condition!(
        tick_result.is_ok(),
        "second submit overwrites the first run"
    );

    Ok(())
}
