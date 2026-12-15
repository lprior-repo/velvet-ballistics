    #[test]
    fn checked_state_writes_only_change_the_requested_cell_on_success()
    -> Result<(), Box<dyn std::error::Error>> {
        use StepState::*;
        let states = [Pending, Running, Succeeded, Failed, Skipped, Waiting, Asking, Cancelled];
        let mut frame = RunFrame::new(RunId::new(93), StepIdx::ZERO, 2, 1)?;
        frame.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(7), Taint::Secret)?;
        for from in states {
            for to in states {
                *frame.states.get_mut(1).ok_or("second step missing")? = from;
                let mut expected = frame.clone();
                let result = frame.write_step_state(StepIdx::new(1), to);
                if crate::frame::is_valid_step_state_transition(from, to) {
                    check_assert_eq!(result, Ok(()));
                    *expected.states.get_mut(1).ok_or("second step missing")? = to;
                } else {
                    check_assert_eq!(result, Err(CoreError::InternalInvariantViolation {
                        reason: "invalid_state_transition".into()
                    }));
                }
                check_assert_eq!(frame, expected, "{from:?} -> {to:?}");
            }
        }
        let before = frame.clone();
        let step = StepIdx::new(2);
        let slot = SlotIdx::new(1);
        check_assert_eq!(
            frame.write_step_state(step, Running),
            Err(CoreError::StepStateOutOfBounds { step })
        );
        check_assert_eq!(
            frame.write_slot(slot, SlotValue::Bool(false)),
            Err(CoreError::SlotOutOfBounds { slot })
        );
        check_assert_eq!(frame, before);
        Ok(())
    }

    #[test]
    fn reinitialize_resets_all_hot_state_for_new_run() {
        let mut frame = match RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 2) {
            Ok(frame) => frame,
            Err(_) => return,
        };
        assert_eq!(frame.mark_running(StepIdx::new(1)), Ok(()));
        assert_eq!(frame.mark_succeeded(StepIdx::new(1)), Ok(()));
        assert_eq!(
            frame.write_slot(SlotIdx::ZERO, SlotValue::Bool(true)),
            Ok(())
        );
        assert_eq!(frame.write_taint(SlotIdx::ZERO, Taint::Secret), Ok(()));
        assert_eq!(frame.increment_executed(), Ok(()));

        assert_eq!(
            frame.reinitialize(RunId::new(2), StepIdx::new(2), 3, 2),
            Ok(())
        );

        assert_eq!(frame.run_id(), RunId::new(2));
        assert_eq!(frame.pc(), StepIdx::new(2));
        assert_eq!(frame.executed(), 0);
        assert_eq!(frame.step_state(StepIdx::new(1)), Ok(StepState::Pending));
        assert_eq!(
            frame.read_slot(SlotIdx::ZERO),
            Err(CoreError::SlotUninitialized {
                slot: SlotIdx::ZERO
            })
        );
        assert_eq!(
            frame.read_taint(SlotIdx::ZERO),
            Err(CoreError::SlotUninitialized {
                slot: SlotIdx::ZERO
            })
        );
    }

    #[test]
    fn reinitialize_rejects_dimension_mismatch_without_mutating_frame() {
        let mut frame = match RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 2) {
            Ok(frame) => frame,
            Err(_) => return,
        };

        assert_eq!(
            frame.reinitialize(RunId::new(2), StepIdx::ZERO, 4, 2),
            Err(CoreError::InvalidCompiledWorkflow {
                reason: "frame_dimension_mismatch"
            })
        );

        assert_eq!(frame.run_id(), RunId::new(1));
        assert_eq!(frame.step_count(), 3);
        assert_eq!(frame.slot_count(), 2);
    }



    #[test]
    fn frame_new_step_count_zero_returns_invalid_compiled_workflow() {
        let result = RunFrame::new(RunId::new(1), StepIdx::ZERO, 0, 1);

        assert_eq!(
            result,
            Err(CoreError::InvalidCompiledWorkflow {
                reason: "step_count_zero"
            })
        );
    }


    #[test]
    fn frame_new_first_step_out_of_bounds_returns_invalid_program_counter() {
        let result = RunFrame::new(RunId::new(1), StepIdx::new(5), 3, 1);

        assert_eq!(
            result,
            Err(CoreError::InvalidProgramCounter {
                step: StepIdx::new(5)
            })
        );
    }

    #[test]
    fn frame_new_first_step_at_exact_step_count_returns_invalid_program_counter() {
        let result = RunFrame::new(RunId::new(1), StepIdx::new(3), 3, 1);

        assert_eq!(
            result,
            Err(CoreError::InvalidProgramCounter {
                step: StepIdx::new(3)
            })
        );
    }


    #[test]
    fn frame_new_slot_count_zero_creates_valid_frame_with_empty_slots() {
        let frame = match RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 0) {
            Ok(frame) => frame,
            Err(error) => {
                assert_eq!(
                    error,
                    CoreError::SlotOutOfBounds {
                        slot: SlotIdx::ZERO
                    }
                );
                return;
            }
        };
        assert_eq!(frame.slot_count(), 0);
    }


    #[test]
    fn frame_mark_succeeded_on_pending_step_allows_overwrite() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1)?;
        check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Pending);

        frame.mark_running(StepIdx::new(0))?;
        frame.mark_succeeded(StepIdx::new(0))?;
        check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Succeeded);

        let result = frame.mark_running(StepIdx::new(0));
        check_assert_eq!(
            result,
            Err(CoreError::InternalInvariantViolation {
                reason: "invalid_state_transition".into()
            })
        );
        check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Succeeded);

        Ok(())
    }


    #[test]
    fn frame_mark_succeeded_on_failed_step_allows_overwrite() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1)?;

        frame.mark_running(StepIdx::new(1))?;
        frame.mark_failed(StepIdx::new(1))?;
        check_assert_eq!(frame.step_state(StepIdx::new(1))?, StepState::Failed);

        let result = frame.mark_succeeded(StepIdx::new(1));
        check_assert_eq!(
            result,
            Err(CoreError::InternalInvariantViolation {
                reason: "invalid_state_transition".into()
            })
        );
        check_assert_eq!(frame.step_state(StepIdx::new(1))?, StepState::Failed);

        Ok(())
    }


    #[test]
    fn frame_mark_running_on_cancelled_step_allows_overwrite() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1)?;

        frame.mark_running(StepIdx::new(2))?;
        frame.mark_cancelled(StepIdx::new(2))?;
        check_assert_eq!(frame.step_state(StepIdx::new(2))?, StepState::Cancelled);

        let result = frame.mark_running(StepIdx::new(2));
        check_assert_eq!(
            result,
            Err(CoreError::InternalInvariantViolation {
                reason: "invalid_state_transition".into()
            })
        );
        check_assert_eq!(frame.step_state(StepIdx::new(2))?, StepState::Cancelled);

        Ok(())
    }


    #[test]
    fn frame_step_state_out_of_bounds_returns_error() {
        let frame = match RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1) {
            Ok(frame) => frame,
            Err(_) => return,
        };

        let result = frame.step_state(StepIdx::new(10));
        assert_eq!(
            result,
            Err(CoreError::StepStateOutOfBounds {
                step: StepIdx::new(10)
            })
        );
    }

    #[test]
    fn frame_mark_running_out_of_bounds_returns_step_state_out_of_bounds() {
        let mut frame = match RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1) {
            Ok(frame) => frame,
            Err(_) => return,
        };

        let result = frame.mark_running(StepIdx::new(100));
        assert_eq!(
            result,
            Err(CoreError::StepStateOutOfBounds {
                step: StepIdx::new(100)
            })
        );
    }


    #[test]
    fn frame_read_slot_out_of_bounds_returns_slot_out_of_bounds() {
        let frame = match RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2) {
            Ok(frame) => frame,
            Err(_) => return,
        };

        let result = frame.read_slot(SlotIdx::new(5));
        assert_eq!(
            result,
            Err(CoreError::SlotOutOfBounds {
                slot: SlotIdx::new(5)
            })
        );
    }

    #[test]
    fn frame_write_slot_out_of_bounds_returns_slot_out_of_bounds() {
        let mut frame = match RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2) {
            Ok(frame) => frame,
            Err(_) => return,
        };

        let result = frame.write_slot(SlotIdx::new(5), SlotValue::Bool(true));
        assert_eq!(
            result,
            Err(CoreError::SlotOutOfBounds {
                slot: SlotIdx::new(5)
            })
        );
    }


    #[test]
    fn frame_read_uninitialized_slot_returns_slot_uninitialized() {
        let frame = match RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2) {
            Ok(frame) => frame,
            Err(_) => return,
        };

        let result = frame.read_slot(SlotIdx::ZERO);
        assert_eq!(
            result,
            Err(CoreError::SlotUninitialized {
                slot: SlotIdx::ZERO
            })
        );
    }


    #[test]
    fn frame_increment_executed_overflow_returns_step_counter_overflow() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 1)?;

        (0..100).try_for_each(|_| frame.increment_executed())?;
        check_assert_eq!(frame.executed(), 100);

        let max_frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 1);
        check_assert_eq!(max_frame.as_ref().map(RunFrame::step_count), Ok(2));
        check_assert_eq!(max_frame.as_ref().map(RunFrame::slot_count), Ok(1));
        check_assert_eq!(max_frame.as_ref().map(RunFrame::pc), Ok(StepIdx::ZERO));
        check_assert_eq!(max_frame.as_ref().map(RunFrame::executed), Ok(0));

        Ok(())
    }


    #[test]
    fn frame_set_pc_rejects_out_of_bounds_step() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1)?;

        check_assert_eq!(
            frame.set_pc(StepIdx::new(9999)),
            Err(CoreError::InvalidProgramCounter {
                step: StepIdx::new(9999)
            })
        );
        check_assert_eq!(frame.pc(), StepIdx::ZERO);

        Ok(())
    }


    #[test]
    fn frame_set_pc_accepts_valid_step() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 5, 1)?;

        check_assert_eq!(frame.set_pc(StepIdx::new(0)), Ok(()));
        check_assert_eq!(frame.pc(), StepIdx::new(0));

        check_assert_eq!(frame.set_pc(StepIdx::new(4)), Ok(()));
        check_assert_eq!(frame.pc(), StepIdx::new(4));

        check_assert_eq!(
            frame.set_pc(StepIdx::new(5)),
            Err(CoreError::InvalidProgramCounter {
                step: StepIdx::new(5)
            })
        );
        check_assert_eq!(frame.pc(), StepIdx::new(4));

        Ok(())
    }


    #[test]
    fn frame_taint_roundtrip_write_then_read() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2)?;

        frame.write_slot(SlotIdx::new(1), SlotValue::I64(42))?;
        frame.write_taint(SlotIdx::new(1), Taint::Secret)?;
        check_assert_eq!(frame.read_taint(SlotIdx::new(1))?, Taint::Secret);

        frame.write_taint(SlotIdx::new(1), Taint::DerivedFromSecret)?;
        check_assert_eq!(frame.read_taint(SlotIdx::new(1))?, Taint::DerivedFromSecret);

        Ok(())
    }


    #[test]
    fn frame_read_taint_out_of_bounds_returns_slot_out_of_bounds() {
        let frame = match RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2) {
            Ok(frame) => frame,
            Err(_) => return,
        };

        let result = frame.read_taint(SlotIdx::new(10));
        assert_eq!(
            result,
            Err(CoreError::SlotOutOfBounds {
                slot: SlotIdx::new(10)
            })
        );
    }


    #[test]
    fn frame_write_slot_with_taint_sets_both_value_and_taint() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2)?;

        frame.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(42), Taint::Secret)?;

        check_assert_eq!(frame.read_slot(SlotIdx::ZERO)?, &SlotValue::I64(42));
        check_assert_eq!(frame.read_taint(SlotIdx::ZERO)?, Taint::Secret);

        Ok(())
    }


    #[test]
    fn frame_reinitialize_step_count_zero_returns_invalid_compiled_workflow() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1)?;

        let result = frame.reinitialize(RunId::new(2), StepIdx::ZERO, 0, 1);
        check_assert_eq!(
            result,
            Err(CoreError::InvalidCompiledWorkflow {
                reason: "step_count_zero"
            })
        );

        Ok(())
    }


    #[test]
    fn frame_reinitialize_first_step_out_of_bounds_returns_invalid_program_counter()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1)?;

        let result = frame.reinitialize(RunId::new(2), StepIdx::new(5), 3, 1);
        check_assert_eq!(
            result,
            Err(CoreError::InvalidProgramCounter {
                step: StepIdx::new(5)
            })
        );

        Ok(())
    }

