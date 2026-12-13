use super::*;

fn linear_flow(count: usize) -> WorkflowFlow {
    WorkflowFlow {
        steps: (0..count)
            .map(|i| StepFlow {
                id: Some(format!("step_{i}")),
                branch_targets: Vec::new(),
                then_target: None,
            })
            .collect(),
    }
}

fn branching_flow() -> WorkflowFlow {
    WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("save".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
            StepFlow {
                id: Some("choose".to_owned()),
                branch_targets: vec![2, 3],
                then_target: None,
            },
            StepFlow {
                id: Some("true_branch".to_owned()),
                branch_targets: vec![],
                then_target: Some(3),
            },
            StepFlow {
                id: Some("done".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
        ],
    }
}

#[test]
fn accepts_linear_flow() {
    let flow = linear_flow(3);
    assert_eq!(validate_control_flow(&flow), Ok(()));
}

#[test]
fn accepts_branching_flow() {
    let flow = branching_flow();
    assert_eq!(validate_control_flow(&flow), Ok(()));
}

#[test]
fn rejects_backward_branch() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("first".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
            StepFlow {
                id: Some("loop".to_owned()),
                branch_targets: vec![0, 2],
                then_target: None,
            },
            StepFlow {
                id: Some("done".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
        ],
    };
    assert!(matches!(
        validate_control_flow(&flow),
        Err(ValidationError::ControlFlowCycle)
    ));
}

#[test]
fn rejects_self_cycle() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("first".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
            StepFlow {
                id: Some("loop".to_owned()),
                branch_targets: vec![1, 2],
                then_target: None,
            },
            StepFlow {
                id: Some("done".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
        ],
    };
    assert!(matches!(
        validate_control_flow(&flow),
        Err(ValidationError::ControlFlowCycle)
    ));
}

#[test]
fn rejects_unreachable_step() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("start".to_owned()),
                branch_targets: vec![2, 3],
                then_target: Some(2),
            },
            StepFlow {
                id: Some("skipped".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
            StepFlow {
                id: Some("target".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
            StepFlow {
                id: Some("done".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
        ],
    };
    assert!(matches!(
        validate_control_flow(&flow),
        Err(ValidationError::UnreachableStep { .. })
    ));
}

#[test]
fn rejects_target_out_of_bounds() {
    let flow = WorkflowFlow {
        steps: vec![StepFlow {
            id: Some("start".to_owned()),
            branch_targets: vec![5],
            then_target: None,
        }],
    };
    assert!(matches!(
        validate_control_flow(&flow),
        Err(ValidationError::InvalidThenTarget)
    ));
}

#[test]
fn accepts_single_step() {
    let flow = WorkflowFlow {
        steps: vec![StepFlow {
            id: Some("done".to_owned()),
            branch_targets: vec![],
            then_target: None,
        }],
    };
    assert_eq!(validate_control_flow(&flow), Ok(()));
}

#[test]
fn rejects_empty_workflow() {
    let flow = WorkflowFlow { steps: vec![] };
    assert!(matches!(
        validate_control_flow(&flow),
        Err(ValidationError::UnreachableStep { .. })
    ));
}

#[test]
fn validate_control_flow_accepts_linear_chain() {
    let flow = linear_flow(3);
    let result = validate_control_flow(&flow);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_control_flow_accepts_branch_and_merge() {
    let flow = branching_flow();
    let result = validate_control_flow(&flow);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_control_flow_rejects_invalid_merge_without_branch() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("first".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
            StepFlow {
                id: Some("loop_back".to_owned()),
                branch_targets: vec![0],
                then_target: None,
            },
        ],
    };
    let result = validate_control_flow(&flow);
    assert_eq!(result, Err(ValidationError::ControlFlowCycle));
}

#[test]
fn validate_reachability_returns_ok_for_connected_graph() {
    let flow = linear_flow(4);
    let result = validate_reachability(&flow);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_reachability_returns_error_for_orphan_step() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("start".to_owned()),
                branch_targets: vec![2, 3],
                then_target: Some(2),
            },
            StepFlow {
                id: Some("orphaned".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
            StepFlow {
                id: Some("target".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
            StepFlow {
                id: Some("done".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
        ],
    };
    let result = validate_reachability(&flow);
    assert_eq!(
        result,
        Err(ValidationError::UnreachableStep {
            step: "orphaned".to_owned(),
        })
    );
}

#[test]
fn validate_forward_only_then_rejects_backward_branch() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("a".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
            StepFlow {
                id: Some("b".to_owned()),
                branch_targets: vec![0],
                then_target: None,
            },
        ],
    };
    let result = validate_forward_only_then(&flow);
    assert_eq!(result, Err(ValidationError::ControlFlowCycle));
}

#[test]
fn validate_forward_only_then_accepts_forward_branch() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("choose".to_owned()),
                branch_targets: vec![1, 2],
                then_target: None,
            },
            StepFlow {
                id: Some("left".to_owned()),
                branch_targets: vec![],
                then_target: Some(2),
            },
            StepFlow {
                id: Some("done".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
        ],
    };
    let result = validate_forward_only_then(&flow);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_control_flow_rejects_out_of_bounds_target_exact() {
    let flow = WorkflowFlow {
        steps: vec![StepFlow {
            id: Some("start".to_owned()),
            branch_targets: vec![99],
            then_target: None,
        }],
    };
    let result = validate_control_flow(&flow);
    assert_eq!(result, Err(ValidationError::InvalidThenTarget));
}

#[test]
fn validate_control_flow_rejects_empty_steps_exact() {
    let flow = WorkflowFlow { steps: vec![] };
    let result = validate_control_flow(&flow);
    assert_eq!(
        result,
        Err(ValidationError::UnreachableStep {
            step: "workflow has no steps".to_owned(),
        })
    );
}

#[test]
fn adversarial_three_step_cycle_a_to_b_to_c_to_a_is_rejected() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("a".to_owned()),
                branch_targets: vec![2],
                then_target: None,
            },
            StepFlow {
                id: Some("b".to_owned()),
                branch_targets: vec![0],
                then_target: None,
            },
            StepFlow {
                id: Some("c".to_owned()),
                branch_targets: vec![1],
                then_target: None,
            },
        ],
    };
    let result = validate_control_flow(&flow);
    assert_eq!(result, Err(ValidationError::ControlFlowCycle));
}

#[test]
fn adversarial_then_target_pointing_to_self_is_rejected() {
    let flow = WorkflowFlow {
        steps: vec![StepFlow {
            id: Some("loop_to_self".to_owned()),
            branch_targets: vec![],
            then_target: Some(0),
        }],
    };
    let result = validate_forward_only_then(&flow);
    assert_eq!(result, Err(ValidationError::ControlFlowCycle));
}

#[test]
fn adversarial_then_target_out_of_bounds_is_rejected() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("first".to_owned()),
                branch_targets: vec![],
                then_target: Some(99),
            },
            StepFlow {
                id: Some("second".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
        ],
    };
    let result = validate_forward_only_then(&flow);
    assert_eq!(result, Err(ValidationError::InvalidThenTarget));
}

#[test]
fn adversarial_backward_then_target_is_rejected() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("start".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
            StepFlow {
                id: Some("go_back".to_owned()),
                branch_targets: vec![],
                then_target: Some(0),
            },
        ],
    };
    let result = validate_forward_only_then(&flow);
    assert_eq!(result, Err(ValidationError::ControlFlowCycle));
}

#[test]
fn adversarial_large_branch_target_out_of_bounds_is_rejected() {
    let flow = WorkflowFlow {
        steps: vec![StepFlow {
            id: Some("big_jump".to_owned()),
            branch_targets: vec![1000],
            then_target: None,
        }],
    };
    let result = validate_control_flow(&flow);
    assert_eq!(result, Err(ValidationError::InvalidThenTarget));
}

#[test]
fn adversarial_isolated_step_not_reachable_from_entry_is_rejected() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("start".to_owned()),
                branch_targets: vec![],
                then_target: Some(2),
            },
            StepFlow {
                id: Some("orphan".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
            StepFlow {
                id: Some("target".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
        ],
    };
    let result = validate_control_flow(&flow);
    assert_eq!(
        result,
        Err(ValidationError::UnreachableStep {
            step: "orphan".to_owned(),
        })
    );
}

#[test]
fn adversarial_step_without_id_orphan_reports_generic_name() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("start".to_owned()),
                branch_targets: vec![],
                then_target: Some(2),
            },
            StepFlow {
                id: None,
                branch_targets: vec![],
                then_target: None,
            },
            StepFlow {
                id: Some("end".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
        ],
    };
    let result = validate_control_flow(&flow);
    assert_eq!(
        result,
        Err(ValidationError::UnreachableStep {
            step: "step_1".to_owned(),
        })
    );
}

#[test]
fn adversarial_multiple_branches_all_forward_are_accepted() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("router".to_owned()),
                branch_targets: vec![1, 2, 3],
                then_target: None,
            },
            StepFlow {
                id: Some("branch_a".to_owned()),
                branch_targets: vec![],
                then_target: Some(3),
            },
            StepFlow {
                id: Some("branch_b".to_owned()),
                branch_targets: vec![],
                then_target: Some(3),
            },
            StepFlow {
                id: Some("merge".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
        ],
    };
    let result = validate_control_flow(&flow);
    assert_eq!(result, Ok(()));
}

#[test]
fn adversarial_zero_target_is_backward_from_step_zero() {
    let flow = WorkflowFlow {
        steps: vec![StepFlow {
            id: Some("self_loop".to_owned()),
            branch_targets: vec![0],
            then_target: None,
        }],
    };
    let result = validate_control_flow(&flow);
    assert_eq!(result, Err(ValidationError::ControlFlowCycle));
}

#[test]
fn adversarial_exact_boundary_target_equals_step_count_is_rejected() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("start".to_owned()),
                branch_targets: vec![2],
                then_target: None,
            },
            StepFlow {
                id: Some("second".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
        ],
    };
    let result = validate_control_flow(&flow);
    assert_eq!(result, Err(ValidationError::InvalidThenTarget));
}

#[test]
fn validate_reachability_handles_duplicate_and_dense_forward_edges() {
    let flow = WorkflowFlow {
        steps: vec![
            StepFlow {
                id: Some("entry".to_owned()),
                branch_targets: vec![1, 1, 2, 2, 3, 3, 3],
                then_target: Some(1),
            },
            StepFlow {
                id: Some("mid_a".to_owned()),
                branch_targets: vec![2, 3, 3],
                then_target: Some(2),
            },
            StepFlow {
                id: Some("mid_b".to_owned()),
                branch_targets: vec![3, 3, 3],
                then_target: Some(3),
            },
            StepFlow {
                id: Some("end".to_owned()),
                branch_targets: vec![],
                then_target: None,
            },
        ],
    };
    assert_eq!(validate_control_flow(&flow), Ok(()));
}
