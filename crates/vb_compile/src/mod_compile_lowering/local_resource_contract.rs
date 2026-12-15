use vb_core::{CompiledNode, CompiledNodeKind as K, ResourceContract};

pub(super) fn include(contract: &mut ResourceContract, node: &CompiledNode) {
    match &node.kind {
        K::ForEachStart { limit, .. } => {
            contract.max_collect_items = contract.max_collect_items.max(limit.get());
        }
        K::ForEachConcurrentStart { limit, at_once, .. } => {
            contract.max_collect_items = contract.max_collect_items.max(limit.get());
            contract.max_fanout = contract.max_fanout.max(at_once.get());
        }
        K::CollectStart {
            limit, page_size, ..
        } => {
            let items = limit.get().max(*page_size);
            contract.max_collect_items = contract.max_collect_items.max(items);
        }
        K::TogetherStart { branches, .. }
        | K::TogetherConcurrentStart { branches, .. }
        | K::FirstSuccessStart { branches, .. } => {
            let fanout = u16::try_from(branches.len()).unwrap_or(u16::MAX);
            contract.max_fanout = contract.max_fanout.max(fanout);
        }
        K::TogetherJoin { branch_count, .. } => {
            contract.max_fanout = contract.max_fanout.max(branch_count.get());
        }
        _ => {}
    }
    if let Some(policy) = node.retry {
        contract.max_retry_attempts = contract.max_retry_attempts.max(policy.max_attempts);
    }
}

#[cfg(test)]
mod tests {
    use super::include;
    use std::fmt::Write as _;
    use vb_core::budget::BudgetDimension;
    use vb_core::workflow::{
        CompiledRetryPolicy, ContractResource, ErrorRouting, NodeContinuation, NodeOutput,
        NodeRouting,
    };
    use vb_core::{
        ActionId, BranchCount, CompiledNode, CompiledNodeKind as K, FanoutLimit, ResourceContract,
        SlotIdx, StepIdx, WorkflowError,
    };

    fn make_node(kind: K, retry: Option<CompiledRetryPolicy>) -> CompiledNode {
        CompiledNode {
            id: StepIdx::new(0),
            output: NodeOutput::Discard,
            routing: NodeRouting {
                next: NodeContinuation::End,
                error: ErrorRouting::None,
            },
            kind,
            retry,
        }
    }

    fn zero_local_contract() -> ResourceContract {
        ResourceContract {
            max_retry_attempts: 0,
            max_fanout: 0,
            max_collect_items: 0,
            ..ResourceContract::DEFAULT
        }
    }

    fn together_yaml(branches: usize) -> String {
        let mut yaml = String::from(
            "version: velvet-ballistics/v1\nname: together_fanout\nwhen: {manual: {}}\nsteps:\n  - id: fanout\n    together:\n      branches:\n",
        );
        for index in 0..branches {
            assert_eq!(
                writeln!(
                    yaml,
                    "        - label: b{index}\n          steps:\n            - id: s{index}\n              set: {{output: v{index}, value: '1'}}"
                ),
                Ok(())
            );
        }
        yaml.push_str("  - id: done\n    finish: {result: '$step.fanout'}\n");
        yaml
    }

    #[test]
    fn include_updates_collect_items_fanout_and_retry_attempts() {
        let mut contract = zero_local_contract();

        include(
            &mut contract,
            &make_node(
                K::ForEachStart {
                    input: SlotIdx::new(0),
                    item_slot: SlotIdx::new(1),
                    limit: FanoutLimit::new(4),
                    body: StepIdx::new(1),
                    done: StepIdx::new(2),
                },
                None,
            ),
        );
        assert_eq!(contract.max_collect_items, 4);

        include(
            &mut contract,
            &make_node(
                K::CollectStart {
                    source: SlotIdx::new(0),
                    limit: FanoutLimit::new(3),
                    page_size: 7,
                    body: StepIdx::new(1),
                    done: StepIdx::new(2),
                },
                None,
            ),
        );
        assert_eq!(contract.max_collect_items, 7);

        include(
            &mut contract,
            &make_node(
                K::ForEachConcurrentStart {
                    input: SlotIdx::new(0),
                    item_slot: SlotIdx::new(1),
                    limit: FanoutLimit::new(9),
                    at_once: BranchCount::new(3),
                    body: StepIdx::new(1),
                    join: StepIdx::new(2),
                },
                None,
            ),
        );
        assert_eq!(contract.max_collect_items, 9);
        assert_eq!(contract.max_fanout, 3);

        include(
            &mut contract,
            &make_node(
                K::TogetherStart {
                    branches: vec![StepIdx::new(1); 4].into_boxed_slice(),
                    join: StepIdx::new(5),
                },
                None,
            ),
        );
        assert_eq!(contract.max_fanout, 4);

        include(
            &mut contract,
            &make_node(
                K::TogetherConcurrentStart {
                    branches: vec![StepIdx::new(1); 5].into_boxed_slice(),
                    join: StepIdx::new(6),
                },
                None,
            ),
        );
        assert_eq!(contract.max_fanout, 5);

        include(
            &mut contract,
            &make_node(
                K::FirstSuccessStart {
                    branches: vec![StepIdx::new(1); 6].into_boxed_slice(),
                    join: StepIdx::new(7),
                },
                None,
            ),
        );
        assert_eq!(contract.max_fanout, 6);

        include(
            &mut contract,
            &make_node(
                K::TogetherJoin {
                    branch_count: BranchCount::new(7),
                    accumulator: SlotIdx::new(0),
                },
                None,
            ),
        );
        assert_eq!(contract.max_fanout, 7);

        include(
            &mut contract,
            &make_node(
                K::Do {
                    action: ActionId::new(1),
                    input: SlotIdx::new(0),
                },
                Some(CompiledRetryPolicy {
                    max_attempts: 4,
                    delay_ms: 0,
                }),
            ),
        );
        assert_eq!(contract.max_retry_attempts, 4);
    }

    #[test]
    fn include_preserves_higher_existing_contract_bounds() {
        let mut contract = ResourceContract::DEFAULT;
        include(
            &mut contract,
            &make_node(
                K::TogetherStart {
                    branches: vec![StepIdx::new(1); 2].into_boxed_slice(),
                    join: StepIdx::new(3),
                },
                Some(CompiledRetryPolicy {
                    max_attempts: 2,
                    delay_ms: 0,
                }),
            ),
        );
        assert_eq!(contract.max_fanout, ResourceContract::DEFAULT.max_fanout);
        assert_eq!(
            contract.max_retry_attempts,
            ResourceContract::DEFAULT.max_retry_attempts
        );
        assert_eq!(
            contract.max_collect_items,
            ResourceContract::DEFAULT.max_collect_items
        );
    }

    #[test]
    fn compiler_inferred_together_fanout_enforces_policy_and_hard_ceilings() {
        let policy_err = crate::compile_workflow(together_yaml(65).as_bytes());
        assert!(matches!(
            policy_err,
            Err(ref errors)
                if matches!(
                    errors.0.as_slice(),
                    [crate::CompileError::UnboundedWorkflow {
                        detail: BudgetDimension::Fanout
                    }]
                )
        ));

        let hard_err = crate::compile_workflow(together_yaml(257).as_bytes());
        assert!(matches!(
            hard_err,
            Err(ref errors)
                if matches!(
                    errors.0.as_slice(),
                    [crate::CompileError::Workflow(
                        WorkflowError::ResourceContractTooLarge {
                            resource: ContractResource::Fanout
                        }
                    )]
                )
        ));
    }
}
