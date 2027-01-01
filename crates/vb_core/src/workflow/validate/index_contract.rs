use super::{
    CompiledNodeKind, ContractResource, SlotIdx, StepIdx, WorkflowError, validate_entry,
    validate_node_id,
};

fn check_entry(raw: u16, count: usize) {
    let entry = StepIdx::new(raw);
    let expected = if usize::from(raw) < count {
        Ok(())
    } else {
        Err(WorkflowError::EntryOutOfBounds { entry })
    };
    assert_eq!(validate_entry(entry, count), expected);
    assert_eq!(validate_entry(entry, count), expected);
}

fn check_id(raw: u16, index: usize) {
    let actual = StepIdx::new(raw);
    let node = crate::workflow::node(
        actual,
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let expected = match u16::try_from(index) {
        Ok(id) if id == raw => Ok(()),
        Ok(id) => Err(WorkflowError::NodeIdMismatch {
            expected: StepIdx::new(id),
            actual,
        }),
        Err(_) => Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::Steps,
        }),
    };
    assert_eq!(validate_node_id(&node, index), expected);
}

#[test]
fn index_boundary_verdicts() {
    for raw in [0, 1, u16::MAX] {
        for index in [0, 1, 2, 65535, 65536, usize::MAX] {
            check_entry(raw, index);
            check_id(raw, index);
        }
    }
}

#[cfg(kani)]
#[kani::proof]
fn entry_verdict_for_every_count() {
    let raw: u16 = kani::any();
    let count: usize = kani::any();
    check_entry(raw, count);
    kani::cover!(usize::from(raw) < count, "entry accepted");
    kani::cover!(usize::from(raw) == count, "first invalid entry");
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(3)]
fn node_id_verdict_for_every_index() {
    let raw: u16 = kani::any();
    let index: usize = kani::any();
    check_id(raw, index);
    kani::cover!(usize::from(raw) == index, "canonical ID");
    kani::cover!(index == 0 && raw != 0, "representable mismatch");
    kani::cover!(index > usize::from(u16::MAX), "unrepresentable index");
}
