#![forbid(unsafe_code)]
use super::kani_idempotency_contract::contract;
use crate::shared::{Gate, ValidationPipeline};
use vb_core::ids::StepIdx;

#[kani::proof]
fn kani_pipeline_composition_soundness() {
    let pipeline = ValidationPipeline::default();
    let contract = contract();
    let action = contract.id;
    let sentinel = action.get() == u16::MAX;
    let entry: StepIdx = kani::any();
    // Project the varying Do and entry checks of the native three-node fixture.
    let result = pipeline.compose(Some(std::slice::from_ref(&contract)), |gate| match gate {
        Gate::NodeKind => crate::gates::gate_10::values::check_action_id(1, action),
        Gate::LoopGraph => crate::gates::gate_11_spans::check_step_in_range(entry, 3, 0, "entry"),
        _ => Ok(()),
    });
    if result.is_ok() {
        assert!(
            entry.as_usize() < 3,
            "entry must be valid when validation passes"
        );
    }
    if sentinel {
        assert!(matches!(
            result,
            Err(crate::ValidationError::NodeKindConstraintViolation { node_index: 1, .. })
        ));
    } else if entry == StepIdx::ZERO {
        assert!(result.is_ok());
    }

    // Independently vary all nine outcomes, including simultaneous errors.
    let failures: [bool; 9] = kani::any();
    let mut visited = 0usize;
    let first = pipeline.compose(Some(std::slice::from_ref(&contract)), |gate| {
        let index = match gate {
            Gate::ExpressionStack => 0,
            Gate::AccessorPaths => 1,
            Gate::SlotReferences => 2,
            Gate::NodeKind => 3,
            Gate::LoopGraph => 4,
            Gate::SlotCycles => 5,
            Gate::SlotTypes => 6,
            Gate::Determinism => 7,
            Gate::Contracts(contracts) => {
                assert_eq!(contracts[0].id, action);
                8
            }
        };
        assert_eq!(visited, index);
        visited += 1;
        if failures[index] { Err(index) } else { Ok(()) }
    });
    let expected = failures.iter().position(|&failed| failed);
    assert_eq!(first.err(), expected);
    assert_eq!(visited, expected.map_or(9, |i| i + 1));
}
