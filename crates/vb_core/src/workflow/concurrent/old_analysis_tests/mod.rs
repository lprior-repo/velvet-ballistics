//! Validation as it was when every concurrent start analyzed the whole plan and every
//! lane walk checked the whole plan again. `analyze.rs`, `lane_walk.rs` and
//! `ownership.rs` here are the files of commit 3ce101f92, unchanged. The one analysis
//! per plan must give the same answer, and the same error, for every plan.

use super::*;
use crate::workflow::{
    ConcurrentAnalysisError, concurrent_backedges, concurrent_group_frame_bound,
    concurrent_lane_end, concurrent_pair, concurrent_peaks, concurrent_regions,
    concurrent_start_entries, concurrent_targets, validate,
};

#[path = "analyze.rs"]
#[allow(dead_code, reason = "the old file is kept whole")]
mod concurrent_analyze;
#[path = "lane_walk.rs"]
mod concurrent_lane_walk;
#[path = "ownership.rs"]
mod concurrent_ownership;
mod plans;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn old_validate_node(node: &CompiledNode, parts: &WorkflowParts) -> Result<(), WorkflowError> {
    // Finishability precedes the shared bounds checks, independently of how
    // often concurrent ownership and lane analysis are performed.
    validate_finishability(node)?;
    validate_node_common(node, parts)?;
    if crate::workflow::concurrent_ownership::is_start(&node.kind) {
        concurrent_pair::validate_concurrent_pair(parts, node.id)?;
        concurrent_start_entries::validate(parts, node)?;
        concurrent_lane_walk::check_start(parts, node.id)?;
        drop(concurrent_analyze::analyze(parts)?);
    }
    if matches!(node.kind, CompiledNodeKind::ConcurrentLaneEnd { .. }) {
        concurrent_lane_end::validate(parts, node)?;
    }
    validate_node_kind(&node.kind, parts)?;
    validate_reduce_branch_targets(node)?;
    validate_for_each_next_targets(node)?;
    local_resources::validate(&node.kind, &parts.resource_contract)
}

/// The node loop of `validate_parts`; what stands before and after it did not change.
fn old_nodes(parts: &WorkflowParts) -> Result<(), WorkflowError> {
    for (index, node) in parts.nodes.iter().enumerate() {
        validate_node_id(node, index)?;
        old_validate_node(node, parts)?;
    }
    Ok(())
}

fn new_nodes(parts: &WorkflowParts) -> Result<(), WorkflowError> {
    let first_start = first_concurrent_start(parts);
    for (index, node) in parts.nodes.iter().enumerate() {
        validate_node_id(node, index)?;
        validate_node(node, parts, first_start)?;
    }
    Ok(())
}

fn same(parts: &WorkflowParts) -> Result<(), proptest::test_runner::TestCaseError> {
    use crate::workflow::{concurrent_analyze as analysis, concurrent_ownership as ownership};
    proptest::prop_assert_eq!(new_nodes(parts), old_nodes(parts));
    proptest::prop_assert_eq!(
        ownership::owners(parts),
        concurrent_ownership::owners(parts)
    );
    proptest::prop_assert_eq!(analysis::analyze(parts), concurrent_analyze::analyze(parts));
    proptest::prop_assert_eq!(
        analysis::analyze_raw(parts),
        concurrent_analyze::analyze_raw(parts)
    );
    Ok(())
}

#[test]
fn missing_continuation_precedes_bad_output_slot_in_both_walks() -> TestResult {
    let mut parts = plans::build(&[], &[]);
    let terminal = parts.nodes.first_mut().ok_or("missing terminal")?;
    terminal.kind = CompiledNodeKind::Nop;
    terminal.output = Some(SlotIdx::new(u16::MAX)).into();
    let expected = Err(WorkflowError::UnfinishableNode {
        step: StepIdx::ZERO,
    });
    check_assert_eq!(old_nodes(&parts), expected);
    check_assert_eq!(new_nodes(&parts), expected);
    Ok(())
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config::with_cases(400))]

    #[test]
    fn one_analysis_accepts_what_the_old_one_accepted(plan in plans::whole()) {
        let parts = plans::build(&plan, &[]);
        proptest::prop_assert_eq!(new_nodes(&parts), Ok(()));
        same(&parts)?;
    }

    #[test]
    fn one_analysis_refuses_a_broken_plan_with_the_old_error(
        plan in plans::whole(),
        damage in plans::damage(),
    ) {
        same(&plans::build(&plan, &damage))?;
    }

    #[test]
    fn one_analysis_reports_a_lane_that_waits_like_the_old_one(
        plan in plans::waiting(),
        damage in plans::damage(),
    ) {
        same(&plans::build(&plan, &[]))?;
        same(&plans::build(&plan, &damage))?;
    }
}

/// The old validation needed minutes for 320 groups and would need hours here.
#[test]
fn a_plan_with_eight_hundred_groups_is_validated_in_seconds() -> TestResult {
    let group = plans::Block::Group(1, vec![vec![]]);
    for count in [200_usize, 800] {
        let mut parts = plans::build(&vec![group.clone(); count], &[]);
        // One result slot for all groups: slot flow bounds steps times slots.
        for node in &mut parts.nodes {
            node.output = node.output.slot().map(|_| SlotIdx::new(1)).into();
        }
        parts.slot_count = 2;
        let started = std::time::Instant::now();
        crate::workflow::CompiledWorkflow::try_from_concurrent_parts(parts)?;
        let elapsed = started.elapsed();
        println!("validated {count} groups in {elapsed:?}");
        check_condition!(elapsed < std::time::Duration::from_secs(60), "{elapsed:?}");
    }
    Ok(())
}
