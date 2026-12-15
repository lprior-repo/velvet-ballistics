#![cfg(test)]
#![forbid(unsafe_code)]

use super::SlotCompiler;
use super::part_04::emit_single_body_set;
use crate::CompileError;
use crate::{StepAst, StepPrimitive};
use proptest::prelude::*;
use vb_core::ids::{SlotIdx, StepIdx};

fn unsupported_body_strategy() -> impl Strategy<Value = Vec<StepAst>> {
    prop_oneof![
        ("\\d+", any::<Option<u32>>())
            .prop_map(|(input, at_once)| StepAst {
                id: "foreach".to_string(),
                name: None,
                condition: None,
                primitive: StepPrimitive::ForEach {
                    variable: "x".to_string(),
                    input,
                    at_once,
                    body: vec![],
                },
                with: None,
                retry: None,
                on_error: None,
                then: None,
            })
            .prop_map(|ast| vec![ast]),
        Just(vec![StepAst {
            id: "together".to_string(),
            name: None,
            condition: None,
            primitive: StepPrimitive::Together { branches: vec![] },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        }]),
        ("\\d+", any::<Option<u32>>(), any::<Option<u32>>()).prop_map(
            |(source, pages, items)| vec![StepAst {
                id: "collect".to_string(),
                name: None,
                condition: None,
                primitive: StepPrimitive::Collect {
                    variable: "x".to_string(),
                    source,
                    pages,
                    items,
                    body: vec![],
                },
                with: None,
                retry: None,
                on_error: None,
                then: None,
            }]
        ),
    ]
}

fn valid_do_body_strategy() -> impl Strategy<Value = Vec<StepAst>> {
    (0u16..128, 0u16..128).prop_map(|(action, input)| {
        vec![StepAst {
            id: "do".to_string(),
            name: None,
            condition: None,
            primitive: StepPrimitive::Do {
                action: action.to_string(),
                input: input.to_string(),
            },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        }]
    })
}

fn valid_set_body_strategy() -> impl Strategy<Value = Vec<StepAst>> {
    any::<i64>().prop_map(|value| {
        vec![StepAst {
            id: "set".to_string(),
            name: None,
            condition: None,
            primitive: StepPrimitive::Set {
                output: "x".to_string(),
                value: value.to_string(),
            },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        }]
    })
}

proptest! {
    #[test]
    fn proptest_body_dispatcher_empty(_unit in Just(())) {
        let empty_body: Vec<StepAst> = vec![];
        let id = StepIdx::new(0);
        let slot = SlotIdx::new(1);
        let mut builder = SlotCompiler::new();

        let result = emit_single_body_set(&empty_body, id, id.as_usize(), slot, None, &mut builder, false);

        prop_assert!(result.is_err(), "empty body must return error");

        let Err(err) = result else {
            return Err(proptest::test_runner::TestCaseError::fail("expected a lowering error"));
        };
        let is_step_field_shape = err.0.iter().any(|e| {
            matches!(e, CompileError::StepFieldShape { field, .. } if *field == "steps")
        });
        prop_assert!(is_step_field_shape, "empty body returns StepFieldShape");
    }
}

proptest! {
    #[test]
    fn proptest_body_dispatcher_unsupported(body in unsupported_body_strategy()) {
        let id = StepIdx::new(0);
        let slot = SlotIdx::new(1);
        let mut builder = SlotCompiler::new();

        let result = emit_single_body_set(&body, id, id.as_usize(), slot, None, &mut builder, false);

        prop_assert!(result.is_err(), "unsupported body must return error");

        let Err(err) = result else {
            return Err(proptest::test_runner::TestCaseError::fail("expected a lowering error"));
        };
        let is_unsupported = err.0.iter().any(|e| {
            matches!(e, CompileError::UnsupportedStepPrimitive { .. })
        });
        prop_assert!(is_unsupported, "unsupported body returns UnsupportedStepPrimitive");
    }
}

proptest! {
    #[test]
    fn proptest_body_dispatcher_invariant_empty(_unit in Just(())) {
        let empty_body: Vec<StepAst> = vec![];
        let id = StepIdx::new(42);
        let slot = SlotIdx::new(1);
        let mut builder = SlotCompiler::new();

        let result = emit_single_body_set(&empty_body, id, id.as_usize(), slot, None, &mut builder, false);

        prop_assert!(result.is_err(), "empty body → error");
        let Err(err) = result else {
            return Err(proptest::test_runner::TestCaseError::fail("expected a lowering error"));
        };
        let is_correct = err.0.iter().any(|e| {
            matches!(e, CompileError::StepFieldShape { step, field, .. }
                if *step == 42 && *field == "steps")
        });
        prop_assert!(is_correct, "empty body → StepFieldShape");
    }

    #[test]
    fn proptest_body_dispatcher_invariant_unsupported(body in unsupported_body_strategy()) {
        let id = StepIdx::new(42);
        let slot = SlotIdx::new(1);
        let mut builder = SlotCompiler::new();

        let result = emit_single_body_set(&body, id, id.as_usize(), slot, None, &mut builder, false);

        prop_assert!(result.is_err(), "unsupported → error");
        let Err(err) = result else {
            return Err(proptest::test_runner::TestCaseError::fail("expected a lowering error"));
        };
        let is_correct = err.0.iter().any(|e| {
            matches!(e, CompileError::UnsupportedStepPrimitive { step, .. }
                if *step == 42)
        });
        prop_assert!(is_correct, "unsupported → UnsupportedStepPrimitive");
    }

    #[test]
    fn proptest_body_dispatcher_invariant_set(body in valid_set_body_strategy()) {
        let id = StepIdx::new(42);
        let slot = SlotIdx::new(1);
        let mut builder = SlotCompiler::new();

        let result = emit_single_body_set(&body, id, id.as_usize(), slot, None, &mut builder, false);

        prop_assert!(result.is_ok(), "valid Set → Ok");
        prop_assert_eq!(builder.nodes.len(), 1, "exactly 1 node emitted");
    }

    #[test]
    fn proptest_body_dispatcher_invariant_do(body in valid_do_body_strategy()) {
        let id = StepIdx::new(42);
        let slot = SlotIdx::new(1);
        let mut builder = SlotCompiler::new();

        let result = emit_single_body_set(&body, id, id.as_usize(), slot, None, &mut builder, false);

        prop_assert!(result.is_ok(), "valid Do → Ok");
        prop_assert_eq!(builder.nodes.len(), 1, "exactly 1 node emitted");
    }
}
