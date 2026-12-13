use proptest::prelude::*;
use vb_core::WorkflowDigest;

fn together_workflow_yaml(branches_yaml: &str) -> String {
    let mut yaml = String::from(
        "version: velvet-ballistics/v1\nname: together_test\nwhen:\n  manual: {}\nsteps:\n",
    );
    yaml.push_str(branches_yaml);
    yaml.push_str("  - id: done\n    finish:\n      result: 0\n");
    yaml
}

fn compile_and_digest(yaml: &str) -> Result<WorkflowDigest, String> {
    let workflow = vb_compile::compile_workflow(yaml.as_bytes())
        .map_err(|e| format!("compile error: {e:?}"))?;
    Ok(workflow.digest())
}

fn together_branch_yaml(labels_and_outputs: &[(&str, &str, &str)]) -> String {
    let mut yaml = String::from("  - id: fanout\n    together:\n      branches:\n");
    for (branch_index, (label, output, value)) in labels_and_outputs.iter().enumerate() {
        yaml.push_str(&format!("        - label: \"{label}\"\n          steps:\n"));
        yaml.push_str(&format!(
            "            - id: set_b{branch_index}\n              set:\n                output: \"{output}\"\n                value: \"{value}\"\n"
        ));
    }
    yaml
}

fn label_strategy() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9_]{0,15}"
}

fn output_strategy() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9_]{0,7}"
}

fn value_strategy() -> impl Strategy<Value = String> {
    "[0-9]{1,4}"
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1000,
        failure_persistence: None,
        .. ProptestConfig::default()
    })]


    #[test]
    fn proptest_together_branch_count_produces_different_digest(
        l1 in label_strategy(),
        o1 in output_strategy(),
        v1 in value_strategy(),
        l2 in label_strategy(),
        o2 in output_strategy(),
        v2 in value_strategy(),
        l3 in label_strategy(),
        o3 in output_strategy(),
        v3 in value_strategy(),
    ) {
        let branches_2 = together_branch_yaml(&[
            (&l1, &o1, &v1),
            (&l2, &o2, &v2),
        ]);
        let yaml_2 = together_workflow_yaml(&branches_2);
        let d2 = compile_and_digest(&yaml_2).map_err(|e| TestCaseError::fail(e))?;

        let branches_3 = together_branch_yaml(&[
            (&l1, &o1, &v1),
            (&l2, &o2, &v2),
            (&l3, &o3, &v3),
        ]);
        let yaml_3 = together_workflow_yaml(&branches_3);
        let d3 = compile_and_digest(&yaml_3).map_err(|e| TestCaseError::fail(e))?;

        prop_assert_ne!(d2, d3,
            "2-branch and 3-branch together workflows must produce different digests");
    }


    #[test]
    fn proptest_together_branch_labels_produce_different_digest(
        la in label_strategy(),
        lb in label_strategy(),
        lc in label_strategy(),
        o1 in output_strategy(),
        v1 in value_strategy(),
        o2 in output_strategy(),
        v2 in value_strategy(),
    ) {
        prop_assume!(la != lb);
        prop_assume!(la != lc);

        let branches_a = together_branch_yaml(&[
            (&la, &o1, &v1),
            (&lb, &o2, &v2),
        ]);
        let branches_b = together_branch_yaml(&[
            (&lc, &o1, &v1),
            (&lb, &o2, &v2),
        ]);

        let da = compile_and_digest(&together_workflow_yaml(&branches_a))
            .map_err(|e| TestCaseError::fail(e))?;
        let db = compile_and_digest(&together_workflow_yaml(&branches_b))
            .map_err(|e| TestCaseError::fail(e))?;

        prop_assert_ne!(da, db,
            "different branch labels must produce different digests");
    }


    #[test]
    fn proptest_together_sub_step_contents_produce_different_digest(
        l1 in label_strategy(),
        l2 in label_strategy(),
        o1 in output_strategy(),
        v1 in value_strategy(),
        v1b in value_strategy(),
    ) {
        prop_assume!(v1 != v1b);

        let branches_a = together_branch_yaml(&[
            (&l1, &o1, &v1),
            (&l2, &o1, &v1),
        ]);
        let branches_b = together_branch_yaml(&[
            (&l1, &o1, &v1b),
            (&l2, &o1, &v1),
        ]);

        let da = compile_and_digest(&together_workflow_yaml(&branches_a))
            .map_err(|e| TestCaseError::fail(e))?;
        let db = compile_and_digest(&together_workflow_yaml(&branches_b))
            .map_err(|e| TestCaseError::fail(e))?;

        prop_assert_ne!(da, db,
            "different sub-step set values must produce different digests");
    }

    #[test]
    fn proptest_together_sub_step_output_produces_different_digest(
        l1 in label_strategy(),
        l2 in label_strategy(),
        o1 in output_strategy(),
        o2 in output_strategy(),
        v1 in value_strategy(),
    ) {
        prop_assume!(o1 != o2);

        let branches_a = together_branch_yaml(&[
            (&l1, &o1, &v1),
            (&l2, &o1, &v1),
        ]);
        let branches_b = together_branch_yaml(&[
            (&l1, &o2, &v1),
            (&l2, &o1, &v1),
        ]);

        let da = compile_and_digest(&together_workflow_yaml(&branches_a))
            .map_err(|e| TestCaseError::fail(e))?;
        let db = compile_and_digest(&together_workflow_yaml(&branches_b))
            .map_err(|e| TestCaseError::fail(e))?;

        prop_assert_ne!(da, db,
            "different sub-step output names must produce different digests");
    }


    #[test]
    fn proptest_together_branch_ordering_produces_different_digest(
        la in label_strategy(),
        lb in label_strategy(),
        o1 in output_strategy(),
        o2 in output_strategy(),
        v1 in value_strategy(),
        v2 in value_strategy(),
    ) {
        prop_assume!(la != lb);

        let branches_ab = together_branch_yaml(&[
            (&la, &o1, &v1),
            (&lb, &o2, &v2),
        ]);
        let branches_ba = together_branch_yaml(&[
            (&lb, &o2, &v2),
            (&la, &o1, &v1),
        ]);

        let dab = compile_and_digest(&together_workflow_yaml(&branches_ab))
            .map_err(|e| TestCaseError::fail(e))?;
        let dba = compile_and_digest(&together_workflow_yaml(&branches_ba))
            .map_err(|e| TestCaseError::fail(e))?;

        prop_assert_ne!(dab, dba,
            "reordered branches must produce different digests");
    }


    #[test]
    fn proptest_together_digest_is_deterministic(
        l1 in label_strategy(),
        l2 in label_strategy(),
        o1 in output_strategy(),
        o2 in output_strategy(),
        v1 in value_strategy(),
        v2 in value_strategy(),
    ) {
        let branches = together_branch_yaml(&[
            (&l1, &o1, &v1),
            (&l2, &o2, &v2),
        ]);
        let yaml = together_workflow_yaml(&branches);

        let d1 = compile_and_digest(&yaml).map_err(|e| TestCaseError::fail(e))?;
        let d2 = compile_and_digest(&yaml).map_err(|e| TestCaseError::fail(e))?;

        prop_assert_eq!(d1, d2,
            "same together workflow must produce same digest (determinism)");
    }


    #[test]
    fn proptest_variable_branch_count_produces_different_digest(
        count in (3usize..=20usize),
    ) {
        let mut branches_yaml = String::from(
            "  - id: fanout\n    together:\n      branches:\n"
        );
        for i in 0..count {
            branches_yaml.push_str(&format!(
                "        - label: \"br{i}\"\n          steps:\n            - id: set_{i}\n              set:\n                output: \"o{i}\"\n                value: \"{i}\"\n"
            ));
        }
        let yaml = together_workflow_yaml(&branches_yaml);
        let d1 = compile_and_digest(&yaml).map_err(|e| TestCaseError::fail(e))?;

        let is_all_zero = d1.as_bytes().iter().all(|&b| b == 0);
        prop_assert!(!is_all_zero,
            "digest for {}-branch together must not be all zeros", count);

        let d2 = compile_and_digest(&yaml).map_err(|e| TestCaseError::fail(e))?;
        prop_assert_eq!(d1, d2,
            "digest for {}-branch together must be deterministic", count);

        let mut more_yaml = String::from(
            "  - id: fanout\n    together:\n      branches:\n"
        );
        for i in 0..count.saturating_add(1) {
            more_yaml.push_str(&format!(
                "        - label: \"br{i}\"\n          steps:\n            - id: set_{i}\n              set:\n                output: \"o{i}\"\n                value: \"{i}\"\n"
            ));
        }
        let yaml_more = together_workflow_yaml(&more_yaml);
        let d_more = compile_and_digest(&yaml_more).map_err(|e| TestCaseError::fail(e))?;
        let more_count = count.saturating_add(1);
        prop_assert_ne!(d1, d_more,
            "{}-branch and {}-branch digests must differ", count, more_count);
    }


    #[test]
    fn proptest_branch_label_length_produces_different_digest(
        la in "[a-z][a-z0-9_]{0,255}",
        lb in "[a-z][a-z0-9_]{0,255}",
        o1 in output_strategy(),
        o2 in output_strategy(),
        v1 in value_strategy(),
        v2 in value_strategy(),
    ) {
        prop_assume!(la != lb);

        let branches_a = together_branch_yaml(&[
            (&la, &o1, &v1),
            (&lb, &o2, &v2),
        ]);
        let branches_b = together_branch_yaml(&[
            (&lb, &o1, &v1),
            (&la, &o2, &v2),
        ]);

        let da = compile_and_digest(&together_workflow_yaml(&branches_a))
            .map_err(|e| TestCaseError::fail(e))?;
        let db = compile_and_digest(&together_workflow_yaml(&branches_b))
            .map_err(|e| TestCaseError::fail(e))?;

        prop_assert_ne!(da, db,
            "workflows with different branch label sets (long labels) must produce different digests");
    }
}
