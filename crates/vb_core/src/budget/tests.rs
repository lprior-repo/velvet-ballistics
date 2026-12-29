use crate::budget::{
    AggregateBudgetError, AggregateResourceBudget, AggregateResourceCapacity,
    AggregateResourceUsage, BoundednessPolicy, BudgetError, LifetimeBudgetError, RunLifetimeBudget,
    ShardUsageSnapshot, WholeWorkflowBudget, check_global_quota, check_tenant_quota,
    validate_aggregate_budget,
};
use crate::engine::StepBudget;
use crate::ids::{ActionId, ConstIdx, ExprIdx, SlotIdx, StepIdx, TenantId};
use crate::workflow::{
    CompiledNode, CompiledNodeKind, ExprBranch, ResourceContract, SlotBranch, WorkflowError, node,
};

include!("tests/basic.rs");

include!("tests/loop_regression.rs");

include!("tests/blackhat.rs");

include!("tests/comprehensive_a.rs");

include!("tests/comprehensive_b.rs");

include!("tests/edge_cases.rs");

include!("tests/overflow.rs");

include!("tests/count_push_a.rs");

include!("tests/count_push_b.rs");

include!("tests/count_push_c1.rs");

include!("tests/count_push_c2.rs");

include!("tests/mutation_killing.rs");

include!("tests/budget_dims.rs");

include!("tests/lifetime.rs");

include!("tests/whole_workflow.rs");
include!("tests/signal_subscription_capacity.rs");
include!("tests/action_passes.rs");
include!("tests/action_pass_properties.rs");

proptest::proptest! {
    #[test]
    fn slice_d_peak(intervals in proptest::collection::vec((1u16..20, 1u16..20, 0usize..10), 0..16)) {
        let owners = intervals.iter().map(|&(start, duration, width)| node(
            StepIdx::new(start), CompiledNodeKind::TogetherStart {
                branches: vec![StepIdx::ZERO; width].into_boxed_slice(),
                join: StepIdx::new(start.strict_add(duration)),
            }, None, None,
        )).collect::<Vec<_>>();
        let expected = (0..40).map(|at| intervals.iter()
            .filter(|&&(start, duration, _)| (start..start.strict_add(duration)).contains(&at))
            .map(|&(_,_,width)| width).sum::<usize>()).max().unwrap_or_default();
        proptest::prop_assert_eq!(crate::budget::compute_max_parallel_in_flight(&owners), Ok(u16::try_from(expected)?));
    }
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config::with_cases(16))]
    #[test]
    fn slice_d_peak_narrowing(width in 65530usize..65543) {
        let owner = node(StepIdx::ZERO, CompiledNodeKind::TogetherStart {
            branches: vec![StepIdx::new(1); width].into_boxed_slice(),
            join: StepIdx::new(2),
        }, None, None);
        let expected = if width > 65535 {
            Err(WorkflowError::StepCountOverflow { actual: u64::try_from(width)? })
        } else {
            Ok(u16::try_from(width)?)
        };
        proptest::prop_assert_eq!(crate::budget::compute_max_parallel_in_flight([&owner]), expected);
    }
}
