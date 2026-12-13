#![forbid(unsafe_code)]

use proptest::prelude::*;
use vb_compile::canonical_digest;
use vb_compile::{StepAst, StepPrimitive, TriggerAst, WorkflowSource};
use vb_yaml::yaml_ast::types::WorkflowSourceParts;

fn timeout_strategy() -> BoxedStrategy<Option<String>> {
    prop_oneof![
        Just(None),
        Just(Some(String::new())),
        "\\PC{1,256}".prop_map(Some),
    ]
    .boxed()
}

proptest! {
    #[test]
    fn prop_digest_ask_ordering(
        prompt in "\\PC{0,512}",
        timeout in timeout_strategy(),
    ) {
        let steps = vec![StepAst {
            id: "ask_step".to_string(),
            name: None,
            condition: None,
            primitive: StepPrimitive::Ask { prompt, timeout },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        }];

        let source = WorkflowSource::new(WorkflowSourceParts {
            version: "velvet-ballistics/v1".to_string(),
            name: "test_workflow".to_string(),
            trigger: TriggerAst::Manual,
            inputs: vec![],
            vars: vec![],
            secrets: vec![],
            steps,
            result: None,
            examples: vec![],
        });

        let digest_first = canonical_digest(&source);
        let digest_second = canonical_digest(&source);

        prop_assert_eq!(
            digest_first, digest_second,
            "TC-002 violated: Ask field hashing order is non-deterministic"
        );
    }
}
