# Source inside the mutation gate's isolated copy, after both helpers are defined.
kernel_mutant expression_failure vb_core/src/engine/expression_failure/failure_kind.rs \
    'FailureKind::IntegerOverflow | FailureKind::DivisionByZero' 'FailureKind::DivisionByZero' 'overflow aborts a first-success group'
kernel_mutant expression_failure vb_core/src/engine/expression_failure/failure_kind.rs \
    'FailureKind::DivisionByZero | FailureKind::Operand' 'FailureKind::Operand' 'division by zero aborts a first-success group'
kernel_mutant expression_failure vb_core/src/engine/expression_failure/failure_kind.rs \
    ' | FailureKind::Operand' ' | FailureKind::Operand | FailureKind::Fatal' 'structural error becomes ordinary'
caller_mutant vb_core/src/engine/expression_failure.rs 'EngineError::IntegerOverflow => FailureKind::IntegerOverflow' \
    'EngineError::IntegerOverflow => FailureKind::Fatal' is_ordinary_expression_failure 'misclassify overflow at the engine boundary'
caller_mutant vb_core/src/numeric.rs 'left.checked_div(right)' 'left.checked_mul(right)' div 'multiply instead of dividing'
caller_mutant vb_core/src/engine/expr_eval/ops.rs 'ExprOp::Mul => eval_numeric_pair(stack, numeric::mul)' \
    'ExprOp::Mul => eval_numeric_pair(stack, numeric::add)' eval_scalar_operator 'dispatch multiplication as addition'
caller_mutant vb_core/src/engine/expr_eval/ops.rs 'ExprOp::Sum => eval_sum(stack, store)' \
    'ExprOp::Sum => eval_count(stack, store)' eval_collection_operator 'count instead of summing'
caller_mutant vb_core/src/engine/expr_eval/ops_text_list.rs 'sum.checked_add(n)' 'sum.checked_sub(n)' eval_sum 'reverse the sum'
caller_mutant vb_runtime/src/engine/execute/concurrent_support.rs 'vb_core::engine::is_ordinary_expression_failure(error)' \
    'true' ordinary_lane_failure 'treat every engine error as ordinary'
caller_mutant vb_runtime/src/engine/drive/loop_step/first_success_error.rs '!ordinary_lane_failure(ctx.plan, step, error)' \
    'false' route_resumed_first_success_error 'skip resumed error classification'
caller_mutant vb_runtime/src/engine/execute/handlers_concurrent/fixed.rs 'work.first_success && ordinary_lane_failure' \
    'ordinary_lane_failure' record_lane_outcome 'skip a failed Together lane'
caller_mutant vb_core/src/replay/mod.rs 'crate::engine::is_ordinary_expression_failure(&error)' \
    'false' eval_expr_for_replay 'replay aborts on ordinary failures'
caller_mutant vb_core/src/replay/step/concurrent.rs 'node.id == *step &&' 'true &&' first_success_can_continue 'accept a different failed PC'
caller_mutant vb_core/src/replay/step/concurrent.rs 'first_success && first_success_can_continue' \
    'first_success_can_continue' replay_fixed_concurrent_start 'replay skips failed Together lane'
