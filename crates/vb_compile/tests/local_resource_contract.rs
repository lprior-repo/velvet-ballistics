#![forbid(unsafe_code)]
#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_core::workflow::ContractResource;
use vb_core::{CompiledNodeKind as K, CompiledWorkflow, WorkflowError, WorkflowParts};

type Checked = fn(WorkflowParts) -> Result<CompiledWorkflow, WorkflowError>;
fn constructors() -> [Checked; 2] {
    [
        CompiledWorkflow::try_from_parts,
        CompiledWorkflow::try_from_concurrent_parts,
    ]
}
const HEADER: &str = "version: velvet-ballistics/v1\nname: local_resources\nwhen: {manual: {}}\n";
const INPUTS: &str = "inputs:\n  items: {is: list, of: any, max: 4}\n";
fn ordinary_foreach() -> Result<CompiledWorkflow, String> {
    vb_compile::compile_workflow(format!("{HEADER}{INPUTS}steps:\n  - id: each\n    for_each:\n      variable: entry\n      input: '$input.items'\n      steps:\n        - id: body\n          set: {{output: value, value: '$entry'}}\n  - id: done\n    finish: {{result: '$input.items'}}\n").as_bytes()).map_err(|e| format!("compiler-derived ordinary foreach: {e:?}"))
}
fn collect() -> Result<CompiledWorkflow, String> {
    vb_compile::compile_workflow(format!("{HEADER}{INPUTS}steps:\n  - id: seed\n    set: {{output: value, value: '1'}}\n  - id: gather\n    collect:\n      variable: batch\n      source: '$input.items'\n      pages: 2\n      items: 3\n      steps:\n        - id: body\n          set: {{output: page, value: '$batch'}}\n  - id: done\n    finish: {{result: '$step.seed'}}\n").as_bytes()).map_err(|e| format!("compiler-derived collect: {e:?}"))
}
fn together() -> Result<CompiledWorkflow, String> {
    vb_compile::compile_workflow(format!("{HEADER}steps:\n  - id: fanout\n    together:\n      branches:\n        - label: a\n          steps:\n            - id: left\n              set: {{output: value, value: '1'}}\n        - label: b\n          steps:\n            - id: right\n              set: {{output: value, value: '2'}}\n  - id: done\n    finish: {{result: '$step.fanout'}}\n").as_bytes()).map_err(|e| format!("compiler-derived together: {e:?}"))
}

#[test]
fn ordinary_foreach_checked_profiles_enforce_declared_item_limit() -> Result<(), String> {
    let workflow = ordinary_foreach()?;
    check_condition!(
        workflow
            .to_parts()
            .nodes
            .iter()
            .any(|node| matches!(node.kind, K::ForEachStart { limit, .. } if limit.get() == 4))
    );
    let mut outcomes = Vec::new();
    for checked in constructors() {
        check_condition!(checked(workflow.to_parts()).is_ok());
        let mut exact = workflow.to_parts();
        exact.resource_contract.max_collect_items = 4;
        check_condition!(checked(exact.clone()).is_ok());
        exact.resource_contract.max_collect_items = 3;
        outcomes.push(checked(exact).map(|_| ()));
    }
    check_assert_eq!(
        outcomes,
        vec![
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::CollectItems
            }),
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::CollectItems
            })
        ]
    );
    Ok(())
}

#[test]
fn collect_checked_profiles_bound_total_items_not_source_page_count() -> Result<(), String> {
    let workflow = collect()?;
    check_condition!(workflow.to_parts().nodes.iter().any(
        |node| matches!(node.kind, K::CollectStart { limit, page_size: 3, .. } if limit.get() == 6)
    ));
    let mut outcomes = Vec::new();
    for checked in constructors() {
        check_condition!(checked(workflow.to_parts()).is_ok());
        let mut exact = workflow.to_parts();
        exact.resource_contract.max_collect_items = 6;
        check_condition!(checked(exact.clone()).is_ok());
        exact.resource_contract.max_collect_items = 5;
        outcomes.push(checked(exact).map(|_| ()));
    }
    check_assert_eq!(
        outcomes,
        vec![
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::CollectItems
            }),
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::CollectItems
            })
        ]
    );
    Ok(())
}

#[test]
fn ordinary_together_checked_profiles_enforce_declared_branch_limit() -> Result<(), String> {
    let workflow = together()?;
    check_condition!(workflow.to_parts().nodes.iter().any(
        |node| matches!(&node.kind, K::TogetherStart { branches, .. } if branches.len() == 2)
    ));
    check_condition!(workflow.to_parts().nodes.iter().any(
        |node| matches!(node.kind, K::TogetherJoin { branch_count, .. } if branch_count.get() == 2)
    ));
    let mut outcomes = Vec::new();
    for checked in constructors() {
        check_condition!(checked(workflow.to_parts()).is_ok());
        let mut exact = workflow.to_parts();
        exact.resource_contract.max_fanout = 2;
        check_condition!(checked(exact.clone()).is_ok());
        exact.resource_contract.max_fanout = 1;
        outcomes.push(checked(exact).map(|_| ()));
    }
    check_assert_eq!(
        outcomes,
        vec![
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::Fanout
            }),
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::Fanout
            })
        ]
    );
    Ok(())
}

fn concurrent_foreach() -> Result<CompiledWorkflow, String> {
    let source = format!(
        "{HEADER}{INPUTS}steps:\n  - id: each\n    for_each:\n      variable: entry\n      input: '$input.items'\n      at_once: 2\n      steps:\n        - id: body\n          set: {{output: value, value: '$entry'}}\n  - id: done\n    finish: {{result: '$input.items'}}\n"
    );
    vb_compile::compile_workflow(source.as_bytes())
        .map_err(|e| format!("concurrent foreach: {e:?}"))
}

#[test]
fn concurrent_foreach_checked_profile_enforces_same_iteration_item_bound() -> Result<(), String> {
    let workflow = concurrent_foreach()?;
    check_condition!(workflow.to_parts().nodes.iter().any(|node| matches!(node.kind, K::ForEachConcurrentStart { limit, at_once, .. } if limit.get() == 4 && at_once.get() == 2)));
    let mut exact = workflow.to_parts();
    exact.resource_contract.max_collect_items = 4;
    exact.resource_contract.max_fanout = 2;
    check_condition!(CompiledWorkflow::try_from_concurrent_parts(exact.clone()).is_ok());
    exact.resource_contract.max_collect_items = 3;
    check_assert_eq!(
        CompiledWorkflow::try_from_concurrent_parts(exact).map(|_| ()),
        Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::CollectItems
        })
    );
    Ok(())
}

#[test]
fn concurrent_foreach_keeps_independent_parallelism_bound_and_profile_barrier() -> Result<(), String>
{
    let workflow = concurrent_foreach()?;
    check_condition!(matches!(
        CompiledWorkflow::try_from_parts(workflow.to_parts()),
        Err(WorkflowError::ConcurrentProfileRequired { .. })
    ));
    for cap in [0, 1, 2] {
        let mut parts = workflow.to_parts();
        parts.resource_contract.max_fanout = cap;
        let result = CompiledWorkflow::try_from_concurrent_parts(parts).map(|_| ());
        let expected = if cap == 2 {
            Ok(())
        } else {
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::Fanout,
            })
        };
        check_assert_eq!(result, expected);
    }
    Ok(())
}

#[test]
fn unused_zero_caps_stay_valid_and_used_zero_caps_are_refused() -> Result<(), String> {
    let plain = vb_compile::compile_workflow(format!("{HEADER}steps:\n  - id: seed\n    set: {{output: value, value: '1'}}\n  - id: done\n    finish: {{result: value}}\n").as_bytes()).map_err(|e| format!("plain workflow: {e:?}"))?;
    for checked in constructors() {
        let mut unused = plain.to_parts();
        unused.resource_contract.max_collect_items = 0;
        unused.resource_contract.max_fanout = 0;
        unused.resource_contract.max_retry_attempts = 0;
        check_condition!(checked(unused).is_ok());
        let mut serial = ordinary_foreach()?.to_parts();
        serial.resource_contract.max_fanout = 0;
        check_condition!(checked(serial.clone()).is_ok());
        serial.resource_contract.max_collect_items = 0;
        check_assert_eq!(
            checked(serial).map(|_| ()),
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::CollectItems
            })
        );
        let mut gather = collect()?.to_parts();
        gather.resource_contract.max_collect_items = 0;
        check_assert_eq!(
            checked(gather).map(|_| ()),
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::CollectItems
            })
        );
        let mut branches = together()?.to_parts();
        branches.resource_contract.max_fanout = 0;
        check_assert_eq!(
            checked(branches).map(|_| ()),
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::Fanout
            })
        );
    }
    Ok(())
}

#[test]
fn compiler_retains_unknown_source_bound_and_binds_truthful_contract_to_digest()
-> Result<(), String> {
    let source = format!(
        "{HEADER}{INPUTS}steps:\n  - id: each\n    for_each:\n      variable: entry\n      input: '$input.items'\n      steps:\n        - id: body\n          set: {{output: value, value: '$entry'}}\n  - id: again\n    for_each:\n      variable: another\n      input: '$step.each'\n      steps:\n        - id: copy\n          set: {{output: value, value: '$another'}}\n  - id: done\n    finish: {{result: '$input.items'}}\n"
    );
    let workflow = vb_compile::compile_workflow(source.as_bytes())
        .map_err(|e| format!("bounded unknown source: {e:?}"))?;
    let limits = workflow
        .to_parts()
        .nodes
        .iter()
        .filter_map(|node| match node.kind {
            K::ForEachStart { limit, .. } => Some(limit.get()),
            _ => None,
        })
        .collect::<Vec<_>>();
    // The second loop reads a list without a declared maximum: 500 items is its limit.
    check_assert_eq!(limits, [4, 500]);
    check_assert_eq!(
        workflow.resource_contract().max_collect_items,
        vb_core::ResourceContract::DEFAULT.max_collect_items
    );
    binds_a_raised_cap_to_the_digest(&source.replacen("max: 4", "max: 1100", 1))
}

fn binds_a_raised_cap_to_the_digest(source: &str) -> Result<(), String> {
    let workflow = vb_compile::compile_workflow(source.as_bytes())
        .map_err(|e| format!("declared source above the default: {e:?}"))?;
    let mut parts = workflow.to_parts();
    check_assert_eq!(parts.resource_contract.max_collect_items, 1100);
    let digest = parts.digest;
    parts.digest = vb_core::WorkflowDigest::from_bytes([0; 32]);
    let bytes = postcard::to_allocvec(&parts).map_err(|e| format!("encode digest input: {e:?}"))?;
    check_assert_eq!(
        digest,
        vb_core::WorkflowDigest::from_bytes(blake3::hash(&bytes).into())
    );
    parts.resource_contract.max_collect_items =
        vb_core::ResourceContract::DEFAULT.max_collect_items;
    let old_bytes =
        postcard::to_allocvec(&parts).map_err(|e| format!("old declared cap bytes: {e:?}"))?;
    check_assert_ne!(blake3::hash(&old_bytes), blake3::hash(&bytes));
    let old: WorkflowParts =
        postcard::from_bytes(&old_bytes).map_err(|e| format!("unchanged parts format: {e:?}"))?;
    for checked in constructors() {
        check_assert_eq!(
            checked(old.clone()).map(|_| ()),
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::CollectItems
            })
        );
    }
    check_assert_eq!(
        ordinary_foreach()?.resource_contract().max_collect_items,
        vb_core::ResourceContract::DEFAULT.max_collect_items
    );
    Ok(())
}

#[test]
fn nested_repeats_past_the_step_policy_are_refused_whole() -> Result<(), String> {
    let source = |attempts: u32| {
        format!(
            "{HEADER}steps:\n  - id: outer\n    repeat:\n      max_attempts: {attempts}\n      steps:\n        - id: inner\n          repeat:\n            max_attempts: {attempts}\n            steps:\n              - id: body\n                set: {{output: value, value: '1'}}\n  - id: done\n    finish: {{result: 0}}\n"
        )
    };
    vb_compile::compile_workflow(source(4).as_bytes()).map_err(|e| format!("small: {e:?}"))?;
    let Err(errors) = vb_compile::compile_workflow(source(4_000).as_bytes()) else {
        return Err("whole workflow policy".to_owned());
    };
    for error in errors.iter() {
        assert_unbounded(error, vb_core::budget::BudgetDimension::TotalSteps);
    }
    Ok(())
}

#[test]
fn compiler_inferred_local_caps_preserve_hard_and_whole_workflow_policy_refusals()
-> Result<(), String> {
    let collect = format!(
        "{HEADER}{INPUTS}steps:\n  - id: gather\n    collect:\n      variable: batch\n      source: '$input.items'\n      pages: 1048577\n      items: 1\n      steps:\n        - id: body\n          set: {{output: page, value: '$batch'}}\n  - id: done\n    finish: {{result: '$input.items'}}\n"
    );
    let supported = vb_compile::compile_workflow(collect.replace("1048577", "1025").as_bytes())
        .map_err(|e| format!("supported item requirement above default: {e:?}"))?;
    check_assert_eq!(supported.resource_contract().max_collect_items, 1025);
    check_condition!(supported.to_parts().nodes.iter().any(|node| matches!(node.kind, K::CollectStart { limit, page_size: 1, .. } if limit.get() == 1025)));
    let Err(errors) = vb_compile::compile_workflow(collect.as_bytes()) else {
        return Err("hard item ceiling".to_owned());
    };
    check_condition!(matches!(
        errors.0.as_slice(),
        [vb_compile::CompileError::InvalidInputSchema { field, .. }] if &**field == "inputs.max"
    ));
    let nested = format!(
        "{HEADER}inputs:\n  items: {{is: list, of: any, max: 1024}}\nsteps:\n  - id: seed\n    set: {{output: value, value: '1'}}\n  - id: outer\n    for_each:\n      variable: entry\n      input: '$input.items'\n      steps:\n        - id: inner\n          for_each:\n            variable: sub\n            input: '$input.items'\n            steps:\n              - id: body\n                set: {{output: value, value: '$sub'}}\n  - id: done\n    finish: {{result: '$step.seed'}}\n"
    );
    let Err(errors) = vb_compile::compile_workflow(nested.as_bytes()) else {
        return Err("nested loops over one list".to_owned());
    };
    check_condition!(matches!(
        errors.0.as_slice(),
        [vb_compile::CompileError::InvalidInputSchema { field, .. }] if &**field == "inputs.max"
    ));
    check_condition!(
        vb_compile::compile_workflow(nested.replace("max: 1024", "max: 4").as_bytes()).is_ok()
    );
    Ok(())
}

fn assert_unbounded(error: &vb_compile::CompileError, detail: vb_core::budget::BudgetDimension) {
    assert_eq!(
        error,
        &vb_compile::CompileError::UnboundedWorkflow { detail }
    );
    assert_eq!(
        error.to_string(),
        format!("compiled workflow IR failed validation: budget policy exceeded: {detail}")
    );
    assert_eq!(error.code().as_str(), "LIMIT_EXCEEDED");
    assert_eq!(error.diagnostic_code().as_str(), "LIMIT_EXCEEDED");
    assert!(std::error::Error::source(error).is_none());
}

#[test]
fn public_budget_error_conversion_preserves_distinct_dimensions() {
    use vb_core::budget::BudgetDimension;
    for detail in [BudgetDimension::TotalSlots, BudgetDimension::TimerEntries] {
        let error = vb_compile::CompileError::from(WorkflowError::BudgetPolicyExceeded { detail });
        assert_unbounded(&error, detail);
    }
}

#[test]
fn public_nonbudget_error_conversion_preserves_payload_source_and_diagnostic() {
    for (original, code) in [
        (
            WorkflowError::ResourceContractExceeded {
                resource: ContractResource::CollectItems,
            },
            "LIMIT_EXCEEDED",
        ),
        (
            WorkflowError::ResourceContractTooLarge {
                resource: ContractResource::CollectItems,
            },
            "LIMIT_EXCEEDED",
        ),
        (
            WorkflowError::StepCountOverflow { actual: u64::MAX },
            "INVALID_COMPILED_WORKFLOW",
        ),
        (
            WorkflowError::DepthOverflow { depth: u16::MAX },
            "LIMIT_EXCEEDED",
        ),
    ] {
        let error = vb_compile::CompileError::from(original.clone());
        assert_eq!(error, vb_compile::CompileError::Workflow(original.clone()));
        assert_eq!(
            error.to_string(),
            format!("compiled workflow IR failed validation: {original}")
        );
        assert_eq!(error.code().as_str(), code);
        assert_eq!(error.diagnostic_code().as_str(), code);
        assert_eq!(
            std::error::Error::source(&error)
                .and_then(|source| source.downcast_ref::<WorkflowError>()),
            Some(&original)
        );
    }
}
