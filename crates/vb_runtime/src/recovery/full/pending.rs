mod events;
mod held_kernel;
#[cfg(test)]
mod lookup;
mod pending_authority;
mod rows;
mod validate;

use vb_core::action::retry;

#[cfg(test)]
use lookup::pending_action_ticket_from_events;
pub(crate) use rows::{ActionAbiRows, PendingTickets};

#[cfg(test)]
mod tests {
    use super::pending_action_ticket_from_events;
    use vb_core::action::{ActionTicket, compute_action_idempotency_key};
    use vb_core::ids::{ActionId, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
    use vb_core::workflow::{
        CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
    };
    use vb_storage::EventSeq;
    use vb_storage::recovery::{
        RecoveredPendingAction, RecoveryFrameSeed, RecoveryRuntimeSummary, UnsupportedRecoveryState,
    };

    fn do_workflow(action: ActionId) -> Result<CompiledWorkflow, String> {
        let mut parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            name: Box::<str>::from("pending_ticket_test"),
            input_slots: Box::from([vb_core::CompiledInputSlot {
                slot: SlotIdx::ZERO,
                kind: vb_core::InputSlotKind::Any,
                constraint: vb_core::CompiledInputConstraint::required(),
            }]),
            digest: WorkflowDigest::from_bytes([0u8; 32]),
            nodes: Box::new([
                node(
                    StepIdx::ZERO,
                    CompiledNodeKind::Do {
                        action,
                        input: SlotIdx::ZERO,
                    },
                    Some(SlotIdx::new(1)),
                    Some(StepIdx::new(1)),
                ),
                node(
                    StepIdx::new(1),
                    CompiledNodeKind::Finish {
                        result: SlotIdx::new(1),
                    },
                    None,
                    None,
                ),
            ]),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 2,
            symbols_count: 0,
            entry: StepIdx::ZERO,
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        };
        let bytes = postcard::to_allocvec(&parts).map_err(|error| error.to_string())?;
        parts.digest = WorkflowDigest::from_bytes(blake3::hash(&bytes).into());
        CompiledWorkflow::try_from_parts(parts).map_err(|error| error.to_string())
    }

    fn seed_for_pending(run: RunId, action: ActionId) -> RecoveryFrameSeed {
        RecoveryFrameSeed {
            summary: RecoveryRuntimeSummary {
                run,
                first_seq: EventSeq::ZERO,
                last_seq: EventSeq::new(5),
                workflow: None,
                steps_started: 1,
                steps_succeeded: 0,
                actions_scheduled: 1,
                actions_resolved: 0,
                suspensions: 0,
                slots_written: 0,
                terminal: None,
            },
            first_step: StepIdx::ZERO,
            step_count: 2,
            slot_count: 2,
            pc: StepIdx::ZERO,
            steps: Vec::new(),
            slots: Vec::new(),
            pending_actions: vec![RecoveredPendingAction {
                step: StepIdx::ZERO,
                action,
            }],
            unsupported: UnsupportedRecoveryState::SUPPORTED,
        }
    }

    fn ticket(
        run: RunId,
        action: ActionId,
        run_attempt: u16,
        attempt: u16,
        capacity: u16,
    ) -> ActionTicket {
        let seq = SeqNo::new(1);
        ActionTicket {
            run,
            step: StepIdx::ZERO,
            seq,
            action,
            run_attempt,
            attempt,
            idempotency_key: compute_action_idempotency_key(run, run_attempt, seq, action),
            capacity,
            fencing_token: 1,
        }
    }

    #[test]
    fn pending_action_rejects_foreign_run_ticket() -> proptest::test_runner::TestCaseResult {
        let action = ActionId::new(1);
        let workflow = do_workflow(action).map_err(proptest::test_runner::TestCaseError::fail)?;
        let abi = WorkflowDigest::from_bytes([0x55; 32]);
        let seed = seed_for_pending(RunId::new(10), action);
        let foreign_run = RunId::new(99);
        let events = [vb_storage::JournalEvent::ActionScheduledTicket {
            run: foreign_run,
            seq: EventSeq::new(2),
            ticket: ticket(foreign_run, action, 1, 1, 2),
            input: SlotIdx::ZERO,
            output: SlotIdx::new(1),
            action_abi_digest: abi,
        }];
        let result = pending_action_ticket_from_events(&seed, &events, &workflow, &[(action, abi)]);
        proptest::prop_assert_eq!(
            result,
            Err(super::validate::cannot_resume_error("pending_actions"))
        );
        Ok(())
    }

    #[test]
    fn pending_action_ignores_foreign_run_resolution() -> proptest::test_runner::TestCaseResult {
        let action = ActionId::new(1);
        let workflow = do_workflow(action).map_err(proptest::test_runner::TestCaseError::fail)?;
        let abi = WorkflowDigest::from_bytes([0x55; 32]);
        let run = RunId::new(10);
        let foreign_run = RunId::new(99);
        let seed = seed_for_pending(run, action);
        let expected_ticket = ticket(run, action, 1, 1, 2);
        let events = [
            vb_storage::JournalEvent::ActionScheduledTicket {
                run,
                seq: EventSeq::new(2),
                ticket: expected_ticket,
                input: SlotIdx::ZERO,
                output: SlotIdx::new(1),
                action_abi_digest: abi,
            },
            vb_storage::JournalEvent::ActionCompletedEvent {
                run: foreign_run,
                seq: EventSeq::new(3),
                step: StepIdx::ZERO,
                action,
                attempt: 1,
            },
        ];
        let recovered =
            pending_action_ticket_from_events(&seed, &events, &workflow, &[(action, abi)])?
                .ok_or_else(|| {
                    proptest::test_runner::TestCaseError::fail("expected recovered pending ticket")
                })?;
        proptest::prop_assert_eq!(recovered.ticket(), expected_ticket);
        Ok(())
    }

    #[test]
    fn pending_action_recovers_only_issued_attempts() -> Result<(), Box<dyn std::error::Error>> {
        let action = ActionId::new(1);
        let workflow = do_workflow(action)?;
        let abi = WorkflowDigest::from_bytes([0x55; 32]);
        let run = RunId::new(10);
        let seed = seed_for_pending(run, action);
        for (attempt, capacity, valid) in [
            (0, 2, false),
            (1, 0, false),
            (2, 2, true),
            (3, 2, false),
            (u16::MAX, u16::MAX, true),
        ] {
            let ticket = ticket(run, action, 1, attempt, capacity);
            let events = [vb_storage::JournalEvent::ActionScheduledTicket {
                run,
                seq: EventSeq::new(2),
                ticket,
                input: SlotIdx::ZERO,
                output: SlotIdx::new(1),
                action_abi_digest: abi,
            }];
            let result =
                pending_action_ticket_from_events(&seed, &events, &workflow, &[(action, abi)]);
            if valid {
                check_assert_eq!(result?.map(|held| held.ticket()), Some(ticket));
            } else {
                check_assert_eq!(
                    result,
                    Err(super::validate::cannot_resume_error("pending_actions"))
                );
            }
        }
        Ok(())
    }

    #[test]
    fn pending_action_rejects_zero_run_attempt_and_over_capacity_attempt()
    -> proptest::test_runner::TestCaseResult {
        let action = ActionId::new(1);
        let workflow = do_workflow(action).map_err(proptest::test_runner::TestCaseError::fail)?;
        let abi = WorkflowDigest::from_bytes([0x55; 32]);
        let run = RunId::new(10);
        let seed = seed_for_pending(run, action);

        let zero_run_attempt = [vb_storage::JournalEvent::ActionScheduledTicket {
            run,
            seq: EventSeq::new(2),
            ticket: ticket(run, action, 0, 1, 2),
            input: SlotIdx::ZERO,
            output: SlotIdx::new(1),
            action_abi_digest: abi,
        }];
        proptest::prop_assert!(
            pending_action_ticket_from_events(
                &seed,
                &zero_run_attempt,
                &workflow,
                &[(action, abi)]
            )
            .is_err()
        );

        let over_capacity = [vb_storage::JournalEvent::ActionScheduledTicket {
            run,
            seq: EventSeq::new(2),
            ticket: ticket(run, action, 1, 3, 2),
            input: SlotIdx::ZERO,
            output: SlotIdx::new(1),
            action_abi_digest: abi,
        }];
        proptest::prop_assert!(
            pending_action_ticket_from_events(&seed, &over_capacity, &workflow, &[(action, abi)])
                .is_err()
        );
        Ok(())
    }
}
