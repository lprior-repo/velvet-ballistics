mod pop_submission_index_tests {
    use super::*;
    use vb_core::workflow::{
        CompiledInputConstraint, CompiledInputSlot, CompiledNodeKind, InputSlotKind,
        ResourceContract, WorkflowParts,
    };

    fn submission()
    -> Result<(ShardCommand, PendingQuotaReservation), proptest::test_runner::TestCaseError> {
        let action = ActionId::new(0);
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            name: Box::from("queue_submission_custody"),
            digest: WorkflowDigest::from_bytes([97; 32]),
            nodes: Box::from([
                vb_core::workflow::node(
                    StepIdx::ZERO,
                    CompiledNodeKind::Do {
                        action,
                        input: SlotIdx::ZERO,
                    },
                    Some(SlotIdx::ZERO),
                    Some(StepIdx::new(1)),
                ),
                vb_core::workflow::node(
                    StepIdx::new(1),
                    CompiledNodeKind::Finish {
                        result: SlotIdx::ZERO,
                    },
                    None,
                    None,
                ),
            ]),
            expressions: Box::from([]),
            accessors: Box::from([]),
            constants: Box::from([]),
            slot_count: 1,
            symbols_count: 0,
            entry: StepIdx::ZERO,
            step_names: Box::from([]),
            resource_contract: ResourceContract::DEFAULT,
            input_slots: Box::from([CompiledInputSlot {
                slot: SlotIdx::ZERO,
                kind: InputSlotKind::Any,
                constraint: CompiledInputConstraint::required(),
            }]),
        })
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        let cost = vb_core::budget::AggregateResourceBudget::from_workflow(&workflow)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?
            .max_cost_units;
        proptest::prop_assert!(cost > 0);
        let tenant = vb_core::ids::TenantId::new(97);
        Ok((
            ShardCommand::SubmitTenantWithInputsAndContracts {
                run: RunId::new(82_201),
                workflow,
                inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
                caps: crate::shard::tests::test_fixtures::contract_capability_for(action),
                action_contracts: crate::shard::tests::test_fixtures::contracts_through(action),
                tenant,
            },
            PendingQuotaReservation {
                tenant: Some(tenant),
                cost_units: cost,
            },
        ))
    }

    fn assert_submission_count(queue: &ShardCommandQueue, run: RunId, count: Option<u32>) {
        assert_eq!(
            ShardCommandQueue::lock_or_recover(&queue.pending_submissions)
                .get(&run)
                .copied(),
            count
        );
    }

    #[test]
    fn real_submit_dequeue_decrements_duplicate_index_without_releasing_custody()
    -> proptest::test_runner::TestCaseResult {
        let (command, quota) = submission()?;
        let run = RunId::new(82_201);
        let queue = ShardCommandQueue::new(3)?;
        let ledger = crate::quota::SharedQuotaLedger::new();
        ledger.set_limits(quota.cost_units, quota.cost_units)?;
        for _ in 0..2 {
            queue.enqueue_with_reservation(command.clone(), Some(3), Some(quota), Some(&ledger))?;
        }
        assert_submission_count(&queue, run, Some(2));
        proptest::prop_assert_eq!(queue.pending_for(run), 2);
        proptest::prop_assert_eq!(ledger.global_usage(), quota.cost_units);
        let mut submissions_locked = false;
        let first = queue
            .pop_unfenced_queued_observed(|| {
                submissions_locked = matches!(
                    queue.pending_submissions.try_lock(),
                    Err(std::sync::TryLockError::WouldBlock)
                );
            })
            .ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail("missing first submission")
            })?;
        proptest::prop_assert!(submissions_locked);
        proptest::prop_assert_eq!(&first.command, &command);
        proptest::prop_assert_eq!(first.quota, Some(quota));
        assert_submission_count(&queue, run, Some(1));
        proptest::prop_assert_eq!(queue.pending_for(run), 1);
        proptest::prop_assert_eq!(ledger.global_usage(), quota.cost_units);
        queue.enqueue_with_reservation(command.clone(), Some(3), Some(quota), Some(&ledger))?;
        assert_submission_count(&queue, run, Some(2));
        for remaining in [Some(1), None] {
            let next = queue.pop_queued().ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail("missing unreserved duplicate")
            })?;
            proptest::prop_assert_eq!(&next.command, &command);
            proptest::prop_assert_eq!(next.quota, None);
            assert_submission_count(&queue, run, remaining);
            proptest::prop_assert_eq!(ledger.global_usage(), quota.cost_units);
        }
        proptest::prop_assert_eq!(queue.pending_for(run), 0);
        proptest::prop_assert_eq!(
            ShardCommandQueue::lock_or_recover(&queue.admitted_depth)
                .get(&run)
                .copied(),
            None
        );
        proptest::prop_assert_eq!((queue.len(), queue.is_empty()), (0, true));
        let held = first.quota.ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("missing returned custody")
        })?;
        ledger.release(held.tenant, held.cost_units)?;
        proptest::prop_assert_eq!(ledger.global_usage(), 0);
        queue.enqueue_with_reservation(command.clone(), Some(3), Some(quota), Some(&ledger))?;
        assert_submission_count(&queue, run, Some(1));
        proptest::prop_assert_eq!(ledger.global_usage(), quota.cost_units);
        let fresh = queue.pop_queued().ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("missing fresh reserved submission")
        })?;
        proptest::prop_assert_eq!(fresh.command, command);
        proptest::prop_assert_eq!(fresh.quota, Some(quota));
        assert_submission_count(&queue, run, None);
        ledger.release(quota.tenant, quota.cost_units)?;
        proptest::prop_assert_eq!(ledger.global_usage(), 0);
        Ok(())
    }

    #[test]
    fn last_submit_removal_keeps_control_depth_but_ends_reservation_suppression()
    -> proptest::test_runner::TestCaseResult {
        let (command, quota) = submission()?;
        let run = RunId::new(82_201);
        let control = ShardCommand::Inspect {
            run,
            correlation: 99,
        };
        let queue = ShardCommandQueue::new(3)?;
        let ledger = crate::quota::SharedQuotaLedger::new();
        ledger.set_limits(quota.cost_units, quota.cost_units)?;
        queue.enqueue_with_reservation(command.clone(), Some(3), Some(quota), Some(&ledger))?;
        queue.enqueue(control.clone())?;
        let first = queue.pop_queued().ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("missing first submission")
        })?;
        proptest::prop_assert_eq!(&first.command, &command);
        proptest::prop_assert_eq!(first.quota, Some(quota));
        assert_submission_count(&queue, run, None);
        proptest::prop_assert_eq!(queue.pending_for(run), 1);
        proptest::prop_assert_eq!(
            ShardCommandQueue::lock_or_recover(&queue.admitted_depth)
                .get(&run)
                .copied(),
            Some(3)
        );
        let charged = ledger.usage();
        let twice = quota
            .cost_units
            .checked_mul(2)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("quota overflow"))?;
        proptest::prop_assert_eq!(
            queue.enqueue_with_reservation(command.clone(), Some(3), Some(quota), Some(&ledger)),
            Err(crate::RuntimeError::ResourceQuotaExceeded {
                resource: "global_quota_cost_units",
                requested: twice,
                available: quota.cost_units,
            })
        );
        proptest::prop_assert_eq!(ledger.usage(), charged);
        assert_submission_count(&queue, run, None);
        proptest::prop_assert_eq!(queue.pending_for(run), 1);
        proptest::prop_assert_eq!(queue.len(), 1);
        proptest::prop_assert_eq!(
            ShardCommandQueue::lock_or_recover(&queue.admitted_depth)
                .get(&run)
                .copied(),
            Some(3)
        );
        ledger.set_limits(twice, twice)?;
        queue.enqueue_with_reservation(command.clone(), Some(3), Some(quota), Some(&ledger))?;
        proptest::prop_assert_eq!(ledger.global_usage(), twice);
        proptest::prop_assert_eq!(
            ledger
                .usage()
                .tenants()
                .tenant_cost_usage(vb_core::ids::TenantId::new(97)),
            Ok(twice)
        );
        assert_submission_count(&queue, run, Some(1));
        proptest::prop_assert_eq!(queue.pending_for(run), 2);
        let next = queue
            .pop_queued()
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing control"))?;
        proptest::prop_assert_eq!(next.command, control);
        proptest::prop_assert_eq!(next.quota, None);
        assert_submission_count(&queue, run, Some(1));
        proptest::prop_assert_eq!(queue.pending_for(run), 1);
        let second = queue.pop_queued().ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("missing second submission")
        })?;
        proptest::prop_assert_eq!(&second.command, &command);
        proptest::prop_assert_eq!(second.quota, Some(quota));
        assert_submission_count(&queue, run, None);
        proptest::prop_assert_eq!(queue.pending_for(run), 0);
        proptest::prop_assert_eq!(
            ShardCommandQueue::lock_or_recover(&queue.admitted_depth)
                .get(&run)
                .copied(),
            None
        );
        proptest::prop_assert_eq!((queue.len(), queue.is_empty()), (0, true));
        proptest::prop_assert_eq!(ledger.global_usage(), twice);
        for envelope in [first, second] {
            let custody = envelope.quota.ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail("missing owned reservation")
            })?;
            ledger.release(custody.tenant, custody.cost_units)?;
        }
        proptest::prop_assert_eq!(ledger.global_usage(), 0);
        proptest::prop_assert_eq!(
            ledger
                .usage()
                .tenants()
                .tenant_cost_usage(vb_core::ids::TenantId::new(97)),
            Ok(0)
        );
        Ok(())
    }
}
