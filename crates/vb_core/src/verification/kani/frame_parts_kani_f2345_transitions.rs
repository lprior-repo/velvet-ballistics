    #[kani::proof]
    fn checked_frame_write() {
        let Ok(mut frame) = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 0) else {
            return;
        };
        let current: StepState = kani::any();
        let next: StepState = kani::any();
        let peer: StepState = kani::any();
        frame.states[0] = peer;
        frame.states[1] = current;
        let allowed = crate::kani_step_state_transition::transition_contract(current, next);
        let result = frame.write_step_state(StepIdx::new(1), next);
        kani::assert(
            if allowed {
                result.is_ok()
            } else {
                matches!(result, Err(CoreError::InternalInvariantViolation {
                    reason: crate::errors::InvariantKind::InvalidStateTransition,
                }))
            },
            "frame write returns exact disposition",
        );
        kani::assert(frame.states[0] == peer, "frame write preserves peer");
        kani::assert(
            frame.states[1] == if allowed { next } else { current },
            "frame write commits only on acceptance",
        );
        kani::cover(allowed && current != next, "nontrivial frame write");
        kani::cover(!allowed, "frame refusal");
    }

    #[kani::proof]
    fn validate_transition_no_panic_random() {
        let current_u8: u8 = kani::any();
        let new_u8: u8 = kani::any();
        let current = step_state_from_u8(current_u8);
        let new = step_state_from_u8(new_u8);
        let _result = validate_transition_inline(current, new);
    }

    #[kani::proof]
    fn validate_transition_idempotent() {
        let state_u8 = kani::any::<u8>();
        let state = step_state_from_u8(state_u8 % 8);
        let result = validate_transition_inline(state, state);
        kani::assert(result, "self-transition always valid");
    }

    #[kani::proof]
    fn validate_transition_running_to_all_valid_targets() {
        let c = StepState::Running;
        let target: StepState = kani::any();
        let result = validate_transition_inline(c, target);
        if target != StepState::Pending {
            kani::assert(result, "Running can transition to non-Pending state");
        } else {
            kani::assert(!result, "Running cannot transition to Pending");
        }
    }

    #[kani::proof]
    fn validate_transition_terminal_blocks_all() {
        let terminal: StepState = kani::any();
        let target: StepState = kani::any();
        let is_terminal = matches!(
            terminal,
            StepState::Succeeded | StepState::Failed | StepState::Skipped | StepState::Cancelled
        );
        kani::assume(is_terminal);
        let result = validate_transition_inline(terminal, target);
        if terminal == target {
            kani::assert(result, "terminal->self allowed");
        } else if terminal == StepState::Succeeded && target == StepState::Pending {
            kani::assert(result, "Succeeded->Pending allowed by proof kernel");
        } else {
            kani::assert(!result, "terminal->other blocked");
        }
    }

