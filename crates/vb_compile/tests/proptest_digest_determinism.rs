#![forbid(unsafe_code)]

use proptest::prelude::*;
use vb_compile::canonical_digest;
use vb_compile::{StepAst, StepPrimitive, TriggerAst, WorkflowSource};
use vb_yaml::yaml_ast::types::WorkflowSourceParts;

fn workflow_source_strategy() -> BoxedStrategy<WorkflowSource> {
    (1usize..=5usize, "\\PC{0,512}", any::<bool>(), "\\PC{0,128}")
        .prop_flat_map(|(num_steps, base_prompt, extra_steps, extra_prompt)| {
            let mut steps = Vec::with_capacity(num_steps);
            steps.push(StepAst {
                id: "ask_0".to_string(),
                name: None,
                condition: None,
                primitive: StepPrimitive::Ask {
                    prompt: base_prompt.clone(),
                    timeout: None,
                },
                with: None,
                retry: None,
                on_error: None,
                then: None,
            });
            for i in 1..num_steps {
                steps.push(StepAst {
                    id: format!("step_{i}"),
                    name: None,
                    condition: None,
                    primitive: if extra_steps {
                        StepPrimitive::Ask {
                            prompt: extra_prompt.clone(),
                            timeout: None,
                        }
                    } else {
                        StepPrimitive::Set {
                            output: format!("out_{i}"),
                            value: i.to_string(),
                        }
                    },
                    with: None,
                    retry: None,
                    on_error: None,
                    then: None,
                });
            }
            Just(WorkflowSource::new(WorkflowSourceParts {
                version: "velvet-ballistics/v1".to_string(),
                name: "test_workflow".to_string(),
                trigger: TriggerAst::Manual,
                inputs: vec![],
                vars: vec![],
                secrets: vec![],
                steps,
                result: None,
                examples: vec![],
            }))
        })
        .boxed()
}

proptest! {
    #[test]
    fn prop_digest_determinism(source in workflow_source_strategy()) {
        let digest_first = canonical_digest(&source);
        let digest_second = canonical_digest(&source);

        prop_assert_eq!(
            digest_first, digest_second,
            "INV-ASK-003 violated: canonical_digest is non-deterministic"
        );
    }
}
