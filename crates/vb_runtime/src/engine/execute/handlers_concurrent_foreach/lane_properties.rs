use super::*;
use crate::engine::execute::concurrent_support::lane_bound;
use crate::engine::execute_tests::{finish_node, make_workflow};
use crate::engine::types::RetryPolicy;
use crate::primitives::collect::CollectStates;
use proptest::prelude::*;
use vb_core::capability::CapabilitySet;
use vb_core::value_store::ValueStore;

proptest! {
    #[test]
    fn lane_append_and_saturated_work_bound(work: usize, n in 0u16..48, result: Option<i64>) {
        let plan = make_workflow(vec![finish_node(0, 0)], 2, &[0])?;
        for units in [work, usize::MAX, usize::from(n)] {
            let wide = (units as u128 + 1) * 8 + 1;
            prop_assert_eq!(lane_bound(&plan, units), usize::try_from(wide).unwrap_or(usize::MAX));
        }
        let mut run = crate::test_harness::fresh_frame(1, 2)?;
        let mut store = ValueStore::new();
        let mut expected = vec![SlotValue::I64(7); usize::from(n)];
        let current = store.insert_list(expected.clone().into_boxed_slice())?;
        let output = SlotIdx::new(0);
        let item = SlotIdx::new(1);
        run.write_slot(output, SlotValue::List(current))?;
        if let Some(value) = result {
            run.write_slot_with_taint(item, SlotValue::I64(value), Taint::Secret)?;
        }
        let lane = ForEachLane {
            spec: ForEachSpec { input: output, item_slot: item, limit: FanoutLimit::new(50), body: StepIdx::ZERO, join: StepIdx::ZERO },
            source: current, count: 50, output, current, completed: expected.len(),
        };
        let mut ctx = NodeDispatchContext {
            plan: &plan, run: &mut run, store: &mut store,
            node: plan.node(StepIdx::ZERO).ok_or(TestCaseError::fail("missing finish"))?,
            contracts: &[], retry_policy: RetryPolicy::NEVER,
            collect_states: &mut CollectStates::new(), granted: &CapabilitySet::empty(),
            state_run_attempt: 1, budget: None, evidence: None, drive_state: None,
        };
        let next = append_lane_result(&mut ctx, &lane, result.map(|_| item))
            .map_err(|e| TestCaseError::fail(format!("{e:?}")))?;
        expected.push(result.map_or(SlotValue::Null, SlotValue::I64));
        prop_assert_eq!(next, expected.len());
        let SlotValue::List(id) = *run.read_slot(output)? else { return Err(TestCaseError::fail("missing list")); };
        prop_assert_eq!(store.list(id)?, expected.as_slice());
        prop_assert_eq!(run.read_taint(output)?, if result.is_some() { Taint::Secret } else { Taint::Clean });
    }
}
