#![forbid(unsafe_code)]

use proptest::prelude::*;
use vb_compile::canonical_digest;
use vb_compile::{StepAst, StepPrimitive, TriggerAst, WorkflowSource};
use vb_yaml::yaml_ast::types::WorkflowSourceParts;

fn source_with_ask_prompt(prompt: String) -> WorkflowSource {
    let steps = vec![StepAst {
        id: "ask_step".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Ask {
            prompt,
            timeout: None,
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }];
    WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps,
        result: None,
        examples: vec![],
    })
}

proptest! {
    #[test]
    fn prop_digest_prompt_sensitivity(
        prompt_a in "\\PC{0,1024}",
        prompt_b in "\\PC{0,1024}",
    ) {
        prop_assume!(prompt_a != prompt_b);

        let source_a = source_with_ask_prompt(prompt_a);
        let source_b = source_with_ask_prompt(prompt_b);

        let digest_a = canonical_digest(&source_a);
        let digest_b = canonical_digest(&source_b);

        prop_assert_ne!(
            digest_a, digest_b,
            "INV-ASK-001 violated: different Ask prompts produced identical canonical digests"
        );
    }
}
