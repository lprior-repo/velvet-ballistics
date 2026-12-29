use crate::{
    RuntimeError,
    shard::{Shard, ShardConfig},
};
use vb_core::workflow::{
    node,
    source_metadata::{CompiledSecretRequirement, WorkflowSourceMetadata},
};
use vb_core::{
    CompiledInputConstraint, CompiledInputSlot, CompiledNodeKind, CompiledWorkflow, CoreError,
    InputDefaultValue, InputSlotKind, ResourceContract, RunFrame, RunId, SlotIdx, SlotValue,
    StepIdx, SymbolId, Taint, WorkflowDigest, WorkflowParts,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn input(slot: SlotIdx, name: &str) -> CompiledInputSlot {
    CompiledInputSlot {
        slot,
        kind: InputSlotKind::Symbol,
        constraint: CompiledInputConstraint {
            secretness: true.into(),
            default_cold: Some(InputDefaultValue::Text(name.into())),
            ..CompiledInputConstraint::required()
        },
    }
}

fn workflow() -> TestResult<CompiledWorkflow> {
    let a = SlotIdx::ZERO;
    let b = SlotIdx::new(1);
    let metadata = WorkflowSourceMetadata::try_new(
        Box::new(["one".into(), "ONE".into(), "two".into(), "TWO".into()]),
        Box::new([
            CompiledSecretRequirement::with_slot(SymbolId::new(0), SymbolId::new(1), a),
            CompiledSecretRequirement::with_slot(SymbolId::new(2), SymbolId::new(3), b),
        ]),
    )?;
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        name: "secret-inputs".into(),
        digest: WorkflowDigest::from_bytes([15; 32]),
        semantic_source_identity: None,
        source_metadata: Some(Box::new(metadata)),
        nodes: Box::new([node(
            StepIdx::ZERO,
            CompiledNodeKind::Finish { result: a },
            None,
            None,
        )]),
        expressions: Box::default(),
        accessors: Box::default(),
        constants: Box::default(),
        slot_count: 2,
        symbols_count: 4,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new(["done".into()]),
        input_slots: Box::new([input(a, "ONE"), input(b, "TWO")]),
    })?)
}

fn binding(state: &str, id: u32) -> TestResult<Option<(SlotValue, Taint)>> {
    let symbol = SlotValue::Symbol(SymbolId::new(id));
    Ok(match state {
        "Empty" => None,
        "Secret" => Some((symbol, Taint::Secret)),
        "Clean" => Some((symbol, Taint::Clean)),
        "Wrong" => Some((SlotValue::Symbol(SymbolId::new(0)), Taint::Secret)),
        _ => return Err(state.into()),
    })
}

#[test]
fn secret_frame_replays_tlc_rows() -> TestResult {
    let workflow = workflow()?;
    let mut shard = Shard::new(ShardConfig::default())?;
    let rows = include_str!("../../tests/fixtures/secret_frame.txt");
    check_assert_eq!(rows.lines().count(), 32);
    for row in rows.lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let [availability, first, second, result, a, b] = fields[..] else {
            return Err(row.into());
        };
        shard.set_available_secret_names(match availability {
            "Present" => std::sync::Arc::from([Box::<str>::from("ONE"), Box::<str>::from("TWO")]),
            "Missing" => std::sync::Arc::from([Box::<str>::from("ONE")]),
            _ => return Err(row.into()),
        });
        let mut frame = RunFrame::new(RunId::new(15), StepIdx::ZERO, 1, 2)?;
        let slots = [
            (SlotIdx::ZERO, 1, first, a),
            (SlotIdx::new(1), 3, second, b),
        ];
        for (slot, id, state, _) in slots {
            if let Some((value, taint)) = binding(state, id)? {
                frame.write_slot_with_taint(slot, value, taint)?;
            }
        }
        let expected = match result {
            "Unavailable" => Err(RuntimeError::SecretUnavailable),
            "Conflict" => Err(CoreError::InternalInvariantViolation {
                reason: "secret_input_binding".into(),
            }
            .into()),
            "Accepted" => Ok(()),
            _ => return Err(row.into()),
        };
        check_assert_eq!(
            shard.initialize_secret_frame(&workflow, &mut frame),
            expected,
            "{row}"
        );
        for (slot, id, _, state) in slots {
            match binding(state, id)? {
                Some(pair) => check_assert_eq!(
                    (*frame.read_slot(slot)?, frame.read_taint(slot)?),
                    pair,
                    "{row}"
                ),
                None => check_condition!(
                    matches!(
                        frame.read_slot(slot),
                        Err(CoreError::SlotUninitialized { .. })
                    ),
                    "{row}"
                ),
            }
        }
    }
    Ok(())
}
