#![forbid(unsafe_code)]
use proptest::prelude::*;
use vb_core::CoreError;
use vb_core::ids::{AccessorIdx, ConstIdx, SlotIdx};
use vb_core::limits::{MAX_EXPRESSION_OPS, MAX_EXPRESSION_STACK};
use vb_core::workflow::{ExprOp, ExprProgram, check_expr_stack_bound};

fn instruction() -> impl Strategy<Value = (ExprOp, usize)> {
    use ExprOp::*;
    prop_oneof![
        4=>prop::sample::select(vec![LoadSlot(SlotIdx::new(0)),LoadConst(ConstIdx::new(0)),LoadAccessor(AccessorIdx::new(0))]).prop_map(|op|(op,0)),
        2=>prop::sample::select(vec![Not,Exists,Length,Empty,Sum,Count,Unique]).prop_map(|op|(op,1)),
        2=>prop::sample::select(vec![Eq,NotEq,Gt,Gte,Lt,Lte,And,Or,Add,Sub,Mul,Div,Contains,StartsWith,EndsWith,Has,Append,Merge,EuclidDiv,EuclidRem]).prop_map(|op|(op,2)),
        1=>Just((AppendIf,3)),
    ]
}

// Interpret operand consumption with a physical stack of instruction positions.
// Report the first illegal operation, even when the final depth would be valid.
fn interpret(code: &[(ExprOp, usize)], capacity: u8) -> Result<u8, CoreError> {
    if code.len() > MAX_EXPRESSION_OPS {
        return Err(CoreError::ResourceLimitExceeded {
            resource: "expression ops",
        });
    }
    let mut operands = Vec::new();
    let mut peak = 0u8;
    for (position, (_, arity)) in code.iter().enumerate() {
        for _ in 0..*arity {
            operands.pop().ok_or(CoreError::ExpressionStackUnderflow)?;
        }
        if operands.len() == usize::from(capacity.min(MAX_EXPRESSION_STACK)) {
            return Err(CoreError::ExpressionStackOverflow { max: capacity });
        }
        operands.push(position);
        if operands.len() > usize::from(peak) {
            peak = u8::try_from(operands.len())
                .map_err(|_| CoreError::ExpressionStackOverflow { max: capacity })?;
        }
    }
    match operands.as_slice() {
        [] => Err(CoreError::ExpressionStackUnderflow),
        [_] => Ok(peak),
        _ => Err(CoreError::InvalidCompiledWorkflow {
            reason: "expression leaves non-single result",
        }),
    }
}

proptest! {
    #[test]
    fn every_prefix_matches_operand_interpreter(
        code in prop::collection::vec(instruction(), 1..49),
        capacity in prop_oneof![0u8..10, any::<u8>()],
    ) {
        let mut ops = Vec::new();
        for end in 0..=code.len() {
            let prefix = code
                .get(..end)
                .ok_or_else(|| TestCaseError::fail("missing prefix"))?;
            prop_assert_eq!(
                check_expr_stack_bound(&ops, capacity),
                interpret(prefix, capacity)
            );
            let constructed = ExprProgram::try_from_ops(ops.clone().into_boxed_slice());
            prop_assert_eq!(
                constructed.map(|p| p.max_stack),
                interpret(prefix, MAX_EXPRESSION_STACK)
            );
            if let Some((op, _)) = code.get(end) {
                ops.push(*op);
            }
        }
    }

    #[test]
    fn balanced_program_requires_the_exact_peak(
        peak in 1u8..=MAX_EXPRESSION_STACK,
        extra in 0usize..32,
    ) {
        let load = ExprOp::LoadSlot(SlotIdx::new(0));
        let mut ops = vec![load; usize::from(peak)];
        ops.extend(std::iter::repeat_n(ExprOp::Not, extra));
        ops.extend(std::iter::repeat_n(ExprOp::Add, usize::from(peak.saturating_sub(1))));
        let program = ExprProgram::try_from_ops(ops.clone().into_boxed_slice())
            .map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert_eq!(&*program.ops, ops.as_slice());
        prop_assert_eq!(program.max_stack, peak);
        prop_assert_eq!(
            ExprProgram::try_from_parts(program.ops.clone(), peak),
            Ok(program)
        );
        prop_assert_eq!(
            ExprProgram::try_from_parts(ops.clone().into_boxed_slice(), peak.saturating_sub(1)),
            Err(CoreError::ExpressionStackOverflow { max: peak.saturating_sub(1) })
        );
        prop_assert_eq!(
            ExprProgram::try_from_parts(ops.into_boxed_slice(), peak.saturating_add(1)),
            Err(CoreError::InvalidCompiledWorkflow {
                reason: "expression max_stack mismatch"
            })
        );
    }

    #[test]
    fn instruction_limit_precedes_operand_errors(
        excess in 1usize..32,
        capacity in any::<u8>(),
    ) {
        let mut ops = vec![ExprOp::Not; MAX_EXPRESSION_OPS.saturating_add(excess)];
        prop_assert_eq!(
            check_expr_stack_bound(&ops, capacity),
            Err(CoreError::ResourceLimitExceeded {
                resource: "expression ops"
            })
        );
        ops.truncate(MAX_EXPRESSION_OPS);
        prop_assert_eq!(
            check_expr_stack_bound(&ops, capacity),
            Err(CoreError::ExpressionStackUnderflow)
        );
    }
}
