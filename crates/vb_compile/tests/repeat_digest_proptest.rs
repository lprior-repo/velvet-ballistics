use proptest::prelude::*;
use vb_compile::compile_workflow;

fn arb_max_attempts() -> impl Strategy<Value = u16> {
    1u16..=u16::MAX
}

fn arb_step_id() -> impl Strategy<Value = String> {
    "[a-z][0-9][a-z0-9]{0,6}".prop_map(|s| s.to_string())
}

fn arb_output_name() -> impl Strategy<Value = String> {
    "[a-z][0-9][a-z0-9]{0,6}".prop_map(|s| s.to_string())
}

fn arb_set_value() -> impl Strategy<Value = String> {
    prop_oneof![
        any::<i64>().prop_map(|v| v.to_string()),
        any::<u8>().prop_map(|v| v.to_string()),
    ]
}

fn repeat_workflow_yaml(
    max_attempts: u16,
    body_step_id: &str,
    output_name: &str,
    value: &str,
) -> String {
    format!(
        "version: velvet-ballistics/v1\nname: repeat_proptest\nwhen:\n  manual: {{}}\nsteps:\n  - id: retry\n    repeat:\n      max_attempts: {max_attempts}\n      steps:\n        - id: {body_step_id}\n          set:\n            output: {output_name}\n            value: \"{value}\"\n  - id: done\n    finish:\n      result: 0\n"
    )
}

fn repeat_workflow_yaml_alt(
    max_attempts: u16,
    body_step_id: &str,
    output_name: &str,
    value: &str,
) -> String {
    format!(
        "version: velvet-ballistics/v1\nname: repeat_proptest_alt\nwhen:\n  manual: {{}}\nsteps:\n  - id: retry\n    repeat:\n      max_attempts: {max_attempts}\n      steps:\n        - id: alt_{body_step_id}\n          set:\n            output: alt_{output_name}\n            value: \"{value}\"\n  - id: done\n    finish:\n      result: 0\n"
    )
}

fn try_compile(yaml: &str) -> Result<vb_core::CompiledWorkflow, String> {
    compile_workflow(yaml.as_bytes()).map_err(|errors| {
        errors
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    })
}

proptest! {
    #[test]
    fn prop_repeat_idempotency(
        max_attempts in arb_max_attempts(),
        id in arb_step_id(),
        output in arb_output_name(),
        value in arb_set_value(),
    ) {
        let yaml = repeat_workflow_yaml(max_attempts, &id, &output, &value);
        let wf1 = try_compile(&yaml).map_err(TestCaseError::fail)?;
        let wf2 = try_compile(&yaml).map_err(TestCaseError::fail)?;

        prop_assert_eq!(
            wf1.digest(),
            wf2.digest(),
            "identical repeat config must produce identical WorkflowDigest"
        );
    }
}

proptest! {
    #[test]
    fn prop_repeat_max_attempts_sensitivity(
        max1 in arb_max_attempts(),
        max2 in arb_max_attempts(),
        id in arb_step_id(),
        output in arb_output_name(),
        value in arb_set_value(),
    ) {
        prop_assume!(max1 != max2);

        let yaml1 = repeat_workflow_yaml(max1, &id, &output, &value);
        let yaml2 = repeat_workflow_yaml(max2, &id, &output, &value);

        let wf1 = try_compile(&yaml1).map_err(TestCaseError::fail)?;
        let wf2 = try_compile(&yaml2).map_err(TestCaseError::fail)?;

        prop_assert_ne!(
            wf1.digest(),
            wf2.digest(),
            "different max_attempts must produce different WorkflowDigest"
        );
    }
}

proptest! {
    #[test]
    fn prop_repeat_body_output_name_sensitivity(
        max_attempts in arb_max_attempts(),
        id in arb_step_id(),
        output1 in arb_output_name(),
        output2 in arb_output_name(),
        value in arb_set_value(),
    ) {
        prop_assume!(output1 != output2);

        let yaml1 = repeat_workflow_yaml(max_attempts, &id, &output1, &value);
        let yaml2 = repeat_workflow_yaml(max_attempts, &id, &output2, &value);

        let wf1 = try_compile(&yaml1).map_err(TestCaseError::fail)?;
        let wf2 = try_compile(&yaml2).map_err(TestCaseError::fail)?;

        prop_assert_ne!(
            wf1.digest(),
            wf2.digest(),
            "different output names in repeat body must produce different WorkflowDigest"
        );
    }
}

proptest! {
    #[test]
    fn prop_repeat_body_value_sensitivity(
        max_attempts in arb_max_attempts(),
        id in arb_step_id(),
        output in arb_output_name(),
        value1 in arb_set_value(),
        value2 in arb_set_value(),
    ) {
        prop_assume!(value1 != value2);

        let yaml1 = repeat_workflow_yaml(max_attempts, &id, &output, &value1);
        let yaml2 = repeat_workflow_yaml(max_attempts, &id, &output, &value2);

        let wf1 = try_compile(&yaml1).map_err(TestCaseError::fail)?;
        let wf2 = try_compile(&yaml2).map_err(TestCaseError::fail)?;

        prop_assert_ne!(
            wf1.digest(),
            wf2.digest(),
            "different Set values in repeat body must produce different WorkflowDigest"
        );
    }
}

proptest! {
    #[test]
    fn prop_repeat_name_in_digest(
        max_attempts in arb_max_attempts(),
        id in arb_step_id(),
        output in arb_output_name(),
        value in arb_set_value(),
    ) {
        let yaml1 = repeat_workflow_yaml(max_attempts, &id, &output, &value);
        let yaml2 = repeat_workflow_yaml_alt(max_attempts, &id, &output, &value);

        let wf1 = try_compile(&yaml1).map_err(TestCaseError::fail)?;
        let wf2 = try_compile(&yaml2).map_err(TestCaseError::fail)?;

        prop_assert_ne!(
            wf1.digest(),
            wf2.digest(),
            "different workflow names must produce different WorkflowDigest even with identical repeat config"
        );
    }
}
