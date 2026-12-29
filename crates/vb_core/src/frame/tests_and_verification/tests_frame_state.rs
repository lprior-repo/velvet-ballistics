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
                if crate::kani_step_state_transition::transition_contract(from, to) {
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

    /// Every (state, next state) pair of `specs/tla/StepState.tla`, written into a
    /// frame through the production setter.
    #[test]
    fn step_state_replays_every_tlc_pair() -> Result<(), Box<dyn std::error::Error>> {
        use StepState::*;
        let states = [Pending, Running, Succeeded, Failed, Skipped, Waiting, Asking, Cancelled];
        let named = |name: &str| {
            states.into_iter().find(|state| format!("{state:?}") == name).ok_or("unknown state")
        };
        let mut frame = RunFrame::new(RunId::new(94), StepIdx::ZERO, 1, 1)?;
        let mut pairs = std::collections::BTreeSet::new();
        for row in include_str!("../../../tests/fixtures/step_state.txt").lines() {
            let mut fields = row.split('|');
            let from = fields.next().ok_or("state missing")?;
            let to = fields.next().ok_or("next state missing")?;
            let allowed = fields.next().ok_or("verdict missing")?;
            *frame.states.get_mut(0).ok_or("step missing")? = named(from)?;
            let mut marked = frame.clone();
            let result = match named(to)? {
                Pending => marked.mark_pending(StepIdx::ZERO),
                Running => marked.mark_running(StepIdx::ZERO),
                Succeeded => marked.mark_succeeded(StepIdx::ZERO),
                Failed => marked.mark_failed(StepIdx::ZERO),
                Skipped => marked.mark_skipped(StepIdx::ZERO),
                Waiting => marked.mark_waiting(StepIdx::ZERO),
                Asking => marked.mark_asking(StepIdx::ZERO),
                Cancelled => marked.mark_cancelled(StepIdx::ZERO),
            };
            let direct = frame.write_step_state(StepIdx::ZERO, named(to)?);
            check_assert_eq!(result, direct, "{row}");
            check_assert_eq!(marked, frame, "{row}");
            let written = direct.is_ok();
            check_assert_eq!(if written { "1" } else { "0" }, allowed, "{row}");
            check_assert_eq!(
                frame.step_state(StepIdx::ZERO)?,
                named(if written { to } else { from })?,
                "{row}"
            );
            pairs.insert((from, to));
        }
        check_assert_eq!(pairs.len(), 64);
        Ok(())
    }

    #[test]
    fn reinitialize_resets_all_hot_state_for_new_run() -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 2)?;
        check_assert_eq!(frame.mark_running(StepIdx::new(1)), Ok(()));
        check_assert_eq!(frame.mark_succeeded(StepIdx::new(1)), Ok(()));
        check_assert_eq!(
            frame.write_slot(SlotIdx::ZERO, SlotValue::Bool(true)),
            Ok(())
        );
        check_assert_eq!(frame.write_taint(SlotIdx::ZERO, Taint::Secret), Ok(()));
        check_assert_eq!(frame.increment_executed(), Ok(()));

        check_assert_eq!(
            frame.reinitialize(RunId::new(2), StepIdx::new(2), 3, 2),
            Ok(())
        );

        check_assert_eq!(frame.run_id(), RunId::new(2));
        check_assert_eq!(frame.pc(), StepIdx::new(2));
        check_assert_eq!(frame.executed(), 0);
        check_assert_eq!(frame.step_state(StepIdx::new(1)), Ok(StepState::Pending));
        check_assert_eq!(
            frame.read_slot(SlotIdx::ZERO),
            Err(CoreError::SlotUninitialized {
                slot: SlotIdx::ZERO
            })
        );
        check_assert_eq!(
            frame.read_taint(SlotIdx::ZERO),
            Err(CoreError::SlotUninitialized {
                slot: SlotIdx::ZERO
            })
        );
        Ok(())
    }

    #[test]
    fn reinitialize_rejects_dimension_mismatch_without_mutating_frame()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 2)?;
        let before = frame.clone();

        check_assert_eq!(
            frame.reinitialize(RunId::new(2), StepIdx::ZERO, 4, 2),
            Err(CoreError::InvalidCompiledWorkflow {
                reason: "frame_dimension_mismatch"
            })
        );

        check_assert_eq!(frame, before);
        Ok(())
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
    fn frame_new_slot_count_zero_creates_valid_frame_with_empty_slots() -> Result<(), Box<dyn std::error::Error>> {
        let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 0)?;
        check_assert_eq!(frame.slot_count(), 0);
        check_assert_eq!(frame.read_slot(SlotIdx::ZERO), Err(CoreError::SlotOutOfBounds { slot: SlotIdx::ZERO }));
        Ok(())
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
    fn frame_step_state_out_of_bounds_returns_error() -> Result<(), Box<dyn std::error::Error>> {
        let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1)?;
        let step = StepIdx::new(10);
        check_assert_eq!(
            frame.step_state(step),
            Err(CoreError::StepStateOutOfBounds { step })
        );
        Ok(())
    }

    #[test]
    fn frame_mark_running_out_of_bounds_returns_step_state_out_of_bounds()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1)?;
        let step = StepIdx::new(100);
        check_assert_eq!(
            frame.mark_running(step),
            Err(CoreError::StepStateOutOfBounds { step })
        );
        Ok(())
    }

    #[test]
    fn frame_read_slot_out_of_bounds_returns_slot_out_of_bounds()
    -> Result<(), Box<dyn std::error::Error>> {
        let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2)?;
        let slot = SlotIdx::new(5);
        check_assert_eq!(
            frame.read_slot(slot),
            Err(CoreError::SlotOutOfBounds { slot })
        );
        Ok(())
    }

    #[test]
    fn frame_write_slot_out_of_bounds_returns_slot_out_of_bounds()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2)?;
        let slot = SlotIdx::new(5);
        check_assert_eq!(
            frame.write_slot(slot, SlotValue::Bool(true)),
            Err(CoreError::SlotOutOfBounds { slot })
        );
        Ok(())
    }

    #[test]
    fn frame_read_uninitialized_slot_returns_slot_uninitialized()
    -> Result<(), Box<dyn std::error::Error>> {
        let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2)?;
        let slot = SlotIdx::ZERO;
        check_assert_eq!(
            frame.read_slot(slot),
            Err(CoreError::SlotUninitialized { slot })
        );
        Ok(())
    }

    #[test]
    fn frame_accounting_replays_tlc_edges() -> Result<(), Box<dyn std::error::Error>> {
        use crate::errors::InvariantKind;
        let mut rows = include_str!("../../../tests/fixtures/frame_accounting.txt").lines();
        for scenario in ["Counter", "Cursor", "Lanes"] {
            let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 1)?;
            frame.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(7), Taint::Secret)?;
            frame.mark_running(StepIdx::ZERO)?;
            frame.charge_executed(u64::MAX - 2)?;
            check_assert_eq!(frame.executed(), u64::MAX - 2);
            for turn in 1..=8 {
                let row = rows.next().ok_or("missing frame transition")?;
                let mut fields = row.split('|');
                let [Some(name), Some(index), Some(op), Some(arg), Some(result), Some(pc),
                     Some(room), Some(active), Some(limit), None] = std::array::from_fn(|_| fields.next())
                else {
                    return Err(format!("malformed frame transition {row}").into());
                };
                check_assert_eq!((name, index.parse::<u16>()?), (scenario, turn));
                let n = arg.parse::<u16>()?;
                let mut expected = frame.clone();
                expected.pc = StepIdx::new(pc.parse()?);
                expected.executed = u64::MAX - room.parse::<u64>()?;
                expected.parallel_in_flight = active.parse()?;
                expected.max_parallel_in_flight = limit.parse()?;
                let before_limit = frame.max_parallel_in_flight();
                let effect = match op {
                    "charge_executed" => frame.charge_executed(u64::from(n)),
                    "increment_executed" if n == 1 => frame.increment_executed(),
                    "set_pc" => frame.set_pc(StepIdx::new(n)),
                    "set_max_parallel_in_flight" => {
                        frame.set_max_parallel_in_flight(n);
                        Ok(())
                    }
                    "add_parallel_in_flight" => frame.add_parallel_in_flight(n),
                    "sub_parallel_in_flight" => frame.sub_parallel_in_flight(n),
                    "increment_executed_checked" | "set_pc_checked" => {
                        let actual = if op == "set_pc_checked" {
                            frame.set_pc_checked(StepIdx::new(n))
                        } else {
                            check_assert_eq!(n, 1);
                            frame.increment_executed_checked()
                        };
                        check_assert_eq!(actual, match result {
                            "Ok" => Some(()),
                            "None" => None,
                            _ => return Err(format!("wrong optional result {row}").into()),
                        });
                        check_assert_eq!(&frame, &expected, "{row}");
                        continue;
                    }
                    _ => return Err(format!("unknown accounting operation {row}").into()),
                };
                let disposition = match result {
                    "Ok" => Ok(()),
                    "CounterOverflow" => Err(CoreError::StepCounterOverflow),
                    "InvalidPC" => Err(CoreError::InvalidProgramCounter { step: StepIdx::new(n) }),
                    "Limit" => Err(CoreError::ParallelLimitExceeded { limit: before_limit }),
                    "Overflow" => Err(CoreError::InternalInvariantViolation {
                        reason: InvariantKind::ParallelInFlightOverflow,
                    }),
                    "Underflow" => Err(CoreError::InternalInvariantViolation {
                        reason: InvariantKind::ParallelInFlightUnderflow,
                    }),
                    _ => return Err(format!("unknown accounting disposition {row}").into()),
                };
                check_assert_eq!(effect, disposition, "{row}");
                check_assert_eq!(&frame, &expected, "{row}");
            }
        }
        check_assert_eq!(rows.next(), None);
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
    fn frame_read_taint_out_of_bounds_returns_slot_out_of_bounds()
    -> Result<(), Box<dyn std::error::Error>> {
        let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2)?;
        let slot = SlotIdx::new(10);
        check_assert_eq!(
            frame.read_taint(slot),
            Err(CoreError::SlotOutOfBounds { slot })
        );
        Ok(())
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

