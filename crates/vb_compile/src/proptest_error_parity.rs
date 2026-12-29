#![cfg(test)]
#![forbid(unsafe_code)]

use super::SlotCompiler;
use super::part_04::emit_single_body_set;
use crate::CompileError;
use crate::{ScalarValue, StepAst, StepPrimitive};
use proptest::prelude::*;
use vb_core::ids::{SlotIdx, StepIdx};

fn unsupported_primitive_strategy() -> impl Strategy<Value = StepPrimitive> {
    prop_oneof![
        ("[a-z]+", any::<Option<u32>>()).prop_map(|(input, at_once)| StepPrimitive::ForEach {
            variable: "x".to_string(),
            input,
            at_once,
            body: vec![],
        }),
        Just(StepPrimitive::Together { branches: vec![] }),
        ("\\d+", any::<Option<u32>>(), any::<Option<u32>>()).prop_map(|(source, pages, items)| {
            StepPrimitive::Collect {
                variable: "x".to_string(),
                source,
                pages,
                items,
                body: vec![],
            }
        }),
        ("[a-z]+", "\\d+").prop_map(|(input, initial)| StepPrimitive::Aggregate {
            variable: "acc".to_string(),
            input,
            each: None,
            initial,
            body: vec![],
        }),
        (1u16..100).prop_map(|max_attempts| StepPrimitive::Repeat {
            max_attempts,
            body: vec![],
        }),
        (any::<Option<String>>()).prop_map(|event| StepPrimitive::Wait {
            event,
            timeout: None
        }),
        (Just("prompt".to_string()), any::<Option<String>>())
            .prop_map(|(prompt, timeout)| { StepPrimitive::Ask { prompt, timeout } }),
        Just(StepPrimitive::Finish {
            result: ScalarValue::Integer(0),
        }),
    ]
}

fn body_with_primitive(primitive: StepPrimitive) -> Vec<StepAst> {
    vec![StepAst {
        id: "test".to_string(),
        name: None,
        condition: None,
        primitive,
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }]
}

proptest! {
    #[test]
    fn proptest_error_parity(primitive in unsupported_primitive_strategy()) {
        let body = body_with_primitive(primitive);
        let id = StepIdx::new(42);
        let slot = SlotIdx::new(1);
        let mut builder = SlotCompiler::new();

        let result = emit_single_body_set(&body, id, id.as_usize(), slot, None, &mut builder, false);

        prop_assert!(result.is_err(), "unsupported primitive must return error");

        let Err(err) = result else {
            return Err(proptest::test_runner::TestCaseError::fail("expected a lowering error"));
        };
        let is_unsupported = err.0.iter().any(|e| {
            matches!(e, CompileError::UnsupportedStepPrimitive { step, .. }
                if *step == 42)
        });
        prop_assert!(is_unsupported, "unsupported primitive returns UnsupportedStepPrimitive with correct step");
    }

    #[test]
    fn proptest_error_parity_empty(step_idx: u16) {
        let empty_body: Vec<StepAst> = vec![];
        let id = StepIdx::new(step_idx);
        let slot = SlotIdx::new(1);
        let mut builder = SlotCompiler::new();

        let result = emit_single_body_set(&empty_body, id, id.as_usize(), slot, None, &mut builder, false);

        prop_assert!(result.is_err(), "empty body must error");
        let Err(err) = result else {
            return Err(proptest::test_runner::TestCaseError::fail("expected a lowering error"));
        };
        let is_correct = err.0.iter().any(|e| {
            matches!(e, CompileError::StepFieldShape { step, field, .. }
                if *step == usize::from(step_idx) && *field == "steps")
        });
        prop_assert!(is_correct, "StepFieldShape with correct step and field");
    }
}
