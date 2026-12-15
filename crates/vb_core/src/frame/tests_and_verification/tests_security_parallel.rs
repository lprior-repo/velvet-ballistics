
    #[test]
    fn frame_reinitialize_resets_all_step_states_to_pending() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1)?;

        frame.mark_running(StepIdx::new(0))?;
        frame.mark_succeeded(StepIdx::new(0))?;
        frame.mark_running(StepIdx::new(1))?;
        frame.mark_failed(StepIdx::new(1))?;
        frame.mark_running(StepIdx::new(2))?;
        frame.mark_cancelled(StepIdx::new(2))?;

        frame.reinitialize(RunId::new(2), StepIdx::new(0), 3, 1)?;

        check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Pending);
        check_assert_eq!(frame.step_state(StepIdx::new(1))?, StepState::Pending);
        check_assert_eq!(frame.step_state(StepIdx::new(2))?, StepState::Pending);

        Ok(())
    }


    #[test]
    fn frame_all_step_state_variants_are_reachable() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 7, 1)?;

        frame.mark_running(StepIdx::new(0))?;
        check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Running);

        frame.mark_running(StepIdx::new(1))?;
        frame.mark_succeeded(StepIdx::new(1))?;
        check_assert_eq!(frame.step_state(StepIdx::new(1))?, StepState::Succeeded);

        frame.mark_running(StepIdx::new(2))?;
        frame.mark_failed(StepIdx::new(2))?;
        check_assert_eq!(frame.step_state(StepIdx::new(2))?, StepState::Failed);

        frame.mark_running(StepIdx::new(3))?;
        frame.mark_skipped(StepIdx::new(3))?;
        check_assert_eq!(frame.step_state(StepIdx::new(3))?, StepState::Skipped);

        frame.mark_running(StepIdx::new(4))?;
        frame.mark_waiting(StepIdx::new(4))?;
        check_assert_eq!(frame.step_state(StepIdx::new(4))?, StepState::Waiting);

        frame.mark_running(StepIdx::new(5))?;
        frame.mark_asking(StepIdx::new(5))?;
        check_assert_eq!(frame.step_state(StepIdx::new(5))?, StepState::Asking);

        frame.mark_running(StepIdx::new(6))?;
        frame.mark_cancelled(StepIdx::new(6))?;
        check_assert_eq!(frame.step_state(StepIdx::new(6))?, StepState::Cancelled);

        Ok(())
    }



    #[test]
    fn security_write_taint_on_uninitialized_slot_returns_slot_uninitialized() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2)?;

        let result = frame.write_taint(SlotIdx::ZERO, Taint::Secret);
        check_assert_eq!(
            result,
            Err(CoreError::SlotUninitialized {
                slot: SlotIdx::ZERO
            })
        );

        frame.write_slot(SlotIdx::ZERO, SlotValue::I64(1))?;
        check_assert_eq!(frame.read_taint(SlotIdx::ZERO)?, Taint::Clean);

        Ok(())
    }


    #[test]
    fn security_read_taint_on_uninitialized_slot_returns_slot_uninitialized() -> Result<(), Box<dyn std::error::Error>> {
        let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2)?;

        let result = frame.read_taint(SlotIdx::ZERO);
        check_assert_eq!(
            result,
            Err(CoreError::SlotUninitialized {
                slot: SlotIdx::ZERO
            })
        );

        Ok(())
    }


    #[test]
    fn security_write_taint_on_initialized_slot_succeeds() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2)?;

        frame.write_slot(SlotIdx::ZERO, SlotValue::Bool(true))?;
        check_assert_eq!(frame.write_taint(SlotIdx::ZERO, Taint::Secret), Ok(()));
        check_assert_eq!(frame.read_taint(SlotIdx::ZERO)?, Taint::Secret);

        Ok(())
    }


    #[test]
    fn security_read_slot_distinguishes_uninitialized_from_out_of_bounds() -> Result<(), Box<dyn std::error::Error>> {
        let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2)?;

        check_assert_eq!(
            frame.read_slot(SlotIdx::ZERO),
            Err(CoreError::SlotUninitialized {
                slot: SlotIdx::ZERO
            })
        );

        check_assert_eq!(
            frame.read_slot(SlotIdx::new(99)),
            Err(CoreError::SlotOutOfBounds {
                slot: SlotIdx::new(99)
            })
        );

        Ok(())
    }


    #[test]
    fn security_overwrite_initialized_slot_succeeds() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2)?;

        frame.write_slot(SlotIdx::ZERO, SlotValue::I64(10))?;
        check_assert_eq!(frame.read_slot(SlotIdx::ZERO)?, &SlotValue::I64(10));

        frame.write_slot(SlotIdx::ZERO, SlotValue::Bool(false))?;
        check_assert_eq!(frame.read_slot(SlotIdx::ZERO)?, &SlotValue::Bool(false));

        Ok(())
    }


    #[test]
    fn security_read_taint_out_of_bounds_returns_slot_out_of_bounds() -> Result<(), Box<dyn std::error::Error>> {
        let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2)?;

        check_assert_eq!(
            frame.read_taint(SlotIdx::new(99)),
            Err(CoreError::SlotOutOfBounds {
                slot: SlotIdx::new(99)
            })
        );

        Ok(())
    }


    #[test]
    fn security_write_taint_out_of_bounds_returns_slot_out_of_bounds() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2)?;

        check_assert_eq!(
            frame.write_taint(SlotIdx::new(99), Taint::Secret),
            Err(CoreError::SlotOutOfBounds {
                slot: SlotIdx::new(99)
            })
        );

        Ok(())
    }


    #[test]
    fn security_write_taint_after_slot_cleared_returns_uninitialized() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 1)?;

        frame.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(1), Taint::Secret)?;
        check_assert_eq!(frame.read_taint(SlotIdx::ZERO)?, Taint::Secret);

        frame.reinitialize(RunId::new(2), StepIdx::ZERO, 2, 1)?;

        check_assert_eq!(
            frame.write_taint(SlotIdx::ZERO, Taint::Secret),
            Err(CoreError::SlotUninitialized {
                slot: SlotIdx::ZERO
            })
        );

        Ok(())
    }


    #[test]
    fn parallel_in_flight_tracks_peak_when_spawning_branches() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1)?;
        frame.set_max_parallel_in_flight(10);

        check_assert_eq!(frame.parallel_in_flight(), 0);

        frame.add_parallel_in_flight(3)?;
        check_assert_eq!(frame.parallel_in_flight(), 3);

        frame.sub_parallel_in_flight(2)?;
        check_assert_eq!(frame.parallel_in_flight(), 1);

        Ok(())
    }

    #[test]
    fn parallel_in_flight_tracks_current_after_join_and_respawn() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 5, 1)?;
        frame.set_max_parallel_in_flight(10);

        frame.add_parallel_in_flight(2)?;
        check_assert_eq!(frame.parallel_in_flight(), 2);

        frame.add_parallel_in_flight(3)?;
        check_assert_eq!(frame.parallel_in_flight(), 5);

        frame.sub_parallel_in_flight(5)?;
        check_assert_eq!(frame.parallel_in_flight(), 0);

        frame.add_parallel_in_flight(4)?;
        check_assert_eq!(frame.parallel_in_flight(), 4);

        frame.add_parallel_in_flight(2)?;
        check_assert_eq!(frame.parallel_in_flight(), 6);

        Ok(())
    }

    #[test]
    fn parallel_in_flight_rejects_configured_limit_without_mutation() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1)?;
        frame.set_max_parallel_in_flight(4);

        frame.add_parallel_in_flight(3)?;
        check_assert_eq!(frame.parallel_in_flight(), 3);

        check_assert_eq!(
            frame.add_parallel_in_flight(2),
            Err(CoreError::ParallelLimitExceeded { limit: 4 })
        );
        check_assert_eq!(frame.parallel_in_flight(), 3);
        check_assert_eq!(frame.max_parallel_in_flight(), 4);

        Ok(())
    }

    #[test]
    fn parallel_in_flight_together_start_join_lifecycle() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 10, 1)?;
        frame.set_max_parallel_in_flight(10);

        check_assert_eq!(frame.parallel_in_flight(), 0);

        frame.add_parallel_in_flight(4)?;
        check_assert_eq!(frame.parallel_in_flight(), 4);

        frame.add_parallel_in_flight(2)?;
        check_assert_eq!(frame.parallel_in_flight(), 6);

        frame.sub_parallel_in_flight(4)?;
        check_assert_eq!(frame.parallel_in_flight(), 2);

        frame.sub_parallel_in_flight(2)?;
        check_assert_eq!(frame.parallel_in_flight(), 0);

        Ok(())
    }

    #[test]
    fn parallel_in_flight_overflow_returns_error() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 1)?;
        frame.set_max_parallel_in_flight(u16::MAX);

        frame.add_parallel_in_flight(u16::MAX)?;
        check_assert_eq!(
            frame.add_parallel_in_flight(2),
            Err(CoreError::InternalInvariantViolation {
                reason: "parallel_in_flight overflow".into()
            })
        );

        Ok(())
    }

    #[test]
    fn parallel_in_flight_underflow_returns_error() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 1)?;

        check_assert_eq!(
            frame.sub_parallel_in_flight(1),
            Err(CoreError::InternalInvariantViolation {
                reason: "parallel_in_flight underflow".into()
            })
        );

        Ok(())
    }


    #[test]
    fn ut_terminal_state_blocks_transitions() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 4, 1)?;

        frame.mark_succeeded(StepIdx::ZERO)?;
        frame.mark_failed(StepIdx::new(1))?;
        frame.mark_cancelled(StepIdx::new(2))?;
        frame.mark_skipped(StepIdx::new(3))?;

        check_assert_eq!(frame.mark_succeeded(StepIdx::ZERO), Ok(()));
        check_assert_eq!(frame.mark_failed(StepIdx::new(1)), Ok(()));
        check_assert_eq!(frame.mark_cancelled(StepIdx::new(2)), Ok(()));
        check_assert_eq!(frame.mark_skipped(StepIdx::new(3)), Ok(()));

        check_assert_eq!(
            frame.mark_running(StepIdx::ZERO),
            Err(CoreError::InternalInvariantViolation {
                reason: "invalid_state_transition".into()
            })
        );
        check_assert_eq!(
            frame.mark_failed(StepIdx::ZERO),
            Err(CoreError::InternalInvariantViolation {
                reason: "invalid_state_transition".into()
            })
        );
        check_assert_eq!(
            frame.mark_waiting(StepIdx::ZERO),
            Err(CoreError::InternalInvariantViolation {
                reason: "invalid_state_transition".into()
            })
        );

        check_assert_eq!(
            frame.mark_running(StepIdx::new(1)),
            Err(CoreError::InternalInvariantViolation {
                reason: "invalid_state_transition".into()
            })
        );
        check_assert_eq!(
            frame.mark_succeeded(StepIdx::new(1)),
            Err(CoreError::InternalInvariantViolation {
                reason: "invalid_state_transition".into()
            })
        );
        check_assert_eq!(
            frame.mark_waiting(StepIdx::new(1)),
            Err(CoreError::InternalInvariantViolation {
                reason: "invalid_state_transition".into()
            })
        );

        check_assert_eq!(
            frame.mark_running(StepIdx::new(2)),
            Err(CoreError::InternalInvariantViolation {
                reason: "invalid_state_transition".into()
            })
        );
        check_assert_eq!(
            frame.mark_succeeded(StepIdx::new(2)),
            Err(CoreError::InternalInvariantViolation {
                reason: "invalid_state_transition".into()
            })
        );

        check_assert_eq!(
            frame.mark_running(StepIdx::new(3)),
            Err(CoreError::InternalInvariantViolation {
                reason: "invalid_state_transition".into()
            })
        );
        check_assert_eq!(
            frame.mark_failed(StepIdx::new(3)),
            Err(CoreError::InternalInvariantViolation {
                reason: "invalid_state_transition".into()
            })
        );

        Ok(())
    }
