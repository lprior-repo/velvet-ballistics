#![forbid(unsafe_code)]
//! Stored plans hold these postcard bytes. Operators and node kinds may only be appended.

use vb_core::ids::*;
use vb_core::workflow::{
    BranchContinuation, CompiledNodeKind as K, Deadline, ErrorSink, ExprBranch, ExprOp as Op,
    SlotBranch,
};

const STORED_OPERATORS: [Op; 29] = [
    Op::LoadSlot(SlotIdx::new(1)),
    Op::LoadConst(ConstIdx::new(2)),
    Op::LoadAccessor(AccessorIdx::new(3)),
    Op::Eq,
    Op::NotEq,
    Op::Gt,
    Op::Gte,
    Op::Lt,
    Op::Lte,
    Op::And,
    Op::Or,
    Op::Not,
    Op::Add,
    Op::Sub,
    Op::Mul,
    Op::Div,
    Op::Contains,
    Op::StartsWith,
    Op::EndsWith,
    Op::Has,
    Op::Exists,
    Op::Length,
    Op::Empty,
    Op::Append,
    Op::AppendIf,
    Op::Merge,
    Op::Sum,
    Op::Count,
    Op::Unique,
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn stored_operators_keep_their_bytes() {
    let stored = STORED_OPERATORS.to_vec();
    let program = postcard::to_allocvec(&stored).unwrap_or_default();
    assert_eq!(
        hex(&program),
        "1d000101020203030405060708090a0b0c0d0e0f101112131415161718191a1b1c"
    );
    assert_eq!(postcard::from_bytes::<Vec<Op>>(&program), Ok(stored));
}

#[test]
fn euclidean_operators_are_appended_after_the_stored_ones() {
    for (op, byte) in [(Op::EuclidDiv, 0x1d), (Op::EuclidRem, 0x1e)] {
        assert_eq!(postcard::to_allocvec(&op), Ok(vec![byte]));
        assert_eq!(postcard::from_bytes::<Op>(&[byte]), Ok(op));
    }
}

fn scalar_kinds() -> Vec<K> {
    let (slot, step) = (SlotIdx::new, StepIdx::new);
    let otherwise = BranchContinuation::Target(step(9));
    vec![
        K::Nop,
        K::SetConst {
            value: ConstIdx::new(1),
        },
        K::Copy { source: slot(2) },
        K::EvalExpr {
            expr: ExprIdx::new(3),
        },
        K::BuildObject {
            fields: Box::from([(SymbolId::new(4), slot(5))]),
        },
        K::BuildList {
            items: Box::from([slot(6), slot(7)]),
        },
        K::Do {
            action: ActionId::new(8),
            input: slot(9),
        },
        K::Choose {
            branches: Box::from([ExprBranch {
                condition: ExprIdx::new(1),
                target: step(2),
            }]),
            otherwise,
        },
        K::ChooseSlot {
            branches: Box::from([SlotBranch {
                condition: slot(1),
                target: step(2),
            }]),
            otherwise: BranchContinuation::End,
        },
    ]
}

fn suspended_kinds() -> Vec<(u8, K)> {
    let (slot, step) = (SlotIdx::new, StepIdx::new);
    vec![
        (
            0x1a,
            K::WaitUntil {
                deadline_slot: slot(1),
            },
        ),
        (
            0x1b,
            K::WaitEvent {
                event: slot(1),
                timeout_slot: Deadline::Unset,
            },
        ),
        (
            0x1c,
            K::Ask {
                prompt: slot(1),
                timeout_slot: Deadline::Slot(slot(2)),
            },
        ),
        (0x1d, K::AskResume { answer: slot(1) }),
        (
            0x1e,
            K::RetryCheck {
                policy_slot: slot(1),
                body: step(2),
                exhausted: step(3),
            },
        ),
        (
            0x1f,
            K::ErrorHandler {
                body: step(1),
                handler: step(2),
                error_slot: ErrorSink::Discard,
            },
        ),
        (0x20, K::Jump { target: step(1) }),
        (0x21, K::Finish { result: slot(1) }),
        (0x26, K::ConcurrentGroupJoin { owner: step(1) }),
    ]
}

#[test]
fn stored_node_kinds_keep_their_bytes() {
    let scalar = postcard::to_allocvec(&scalar_kinds()).unwrap_or_default();
    assert_eq!(
        hex(&scalar),
        "090001010202030304010405050206070608090701010201090801010200"
    );
    for (tag, kind) in suspended_kinds() {
        let bytes = postcard::to_allocvec(&kind).unwrap_or_default();
        assert_eq!(bytes.first(), Some(&tag), "{kind:?}");
        assert_eq!(postcard::from_bytes::<K>(&bytes), Ok(kind));
    }
}
