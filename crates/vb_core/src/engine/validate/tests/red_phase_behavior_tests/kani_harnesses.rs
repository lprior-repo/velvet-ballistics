use super::*;

// Inspect the result by reference. Verification ends before fixture
// cleanup so CBMC need not expand drop glue for capability vectors
// in unreachable error variants.
// Digests do not influence resource or graph validity. Vary every byte
// so the contract covers the default fixture and arbitrary identities.
fn with_digest(mut parts: WorkflowParts) -> WorkflowParts {
    // Generate the full identity without a 32-iteration array loop, which
    // would also expand every unreachable routing branch 32 times.
    let byte = kani::any::<u8>;
    parts.digest = WorkflowDigest::from_bytes([
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
        byte(),
    ]);
    parts
}

// The native regression below runs the entire constructor. Here we
// quantify over every entry and node count at its production gate.
#[kani::proof]
#[kani::unwind(1)]
fn validation_compiled_workflow_is_deterministic() {
    use crate::workflow::validate_entry;
    let entry = StepIdx::new(kani::any());
    let count: usize = kani::any();
    let first = validate_entry(entry, count);
    let second = validate_entry(entry, count);
    kani::cover!(first.is_ok(), "entry accepted");
    kani::cover!(first.is_err(), "entry refused");
    assert_entry_verdict(entry, count, &first);
    assert_entry_verdict(entry, count, &second);
}

fn assert_entry_verdict(entry: StepIdx, count: usize, result: &Result<(), WorkflowError>) {
    if usize::from(entry.get()) < count {
        assert!(result.is_ok());
    } else {
        assert!(
            matches!(result, Err(WorkflowError::EntryOutOfBounds {entry: actual}) if *actual == entry)
        );
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn validate_compiled_workflow_never_panics_on_valid_input() {
    let id: u16 = kani::any();
    let index: usize = kani::any();
    let node = finish_node(id, 0);
    let result = crate::workflow::validate_node_id(&node, index);
    kani::cover!(result.is_ok(), "canonical ID");
    kani::cover!(index > usize::from(u16::MAX), "unrepresentable index");
    if usize::from(id) == index {
        assert!(result.is_ok());
    } else if let Ok(expected_id) = u16::try_from(index) {
        assert!(
            matches!(result, Err(WorkflowError::NodeIdMismatch {expected, actual}) if expected.get() == expected_id && actual.get() == id)
        );
    } else {
        assert!(matches!(
            result,
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::Steps
            })
        ));
    }
    std::mem::forget(node);
}

// The fixture has a 32-byte digest and at most
// two nodes, one input and a four-byte name. Include the loop exit.
#[kani::proof]
#[kani::unwind(33)]
fn validate_node_bounds_never_panics_valid_chain() {
    let parts = with_digest(valid_parts_with_nodes(vec![
        nop_node_with_next(0, 1),
        finish_node(1, 0),
    ]));
    let result = validate_node_bounds(&parts);
    assert!(result.is_ok());
    std::mem::forget((result, parts));
}

// The fixture has a 32-byte digest and at most
// two nodes, one input and a four-byte name. Include the loop exit.
#[kani::proof]
#[kani::unwind(33)]
fn validate_resource_contract_never_panics_default() {
    let parts = with_digest(valid_parts());
    let result = validate_resource_contract(&parts);
    assert!(result.is_ok());
    std::mem::forget((result, parts));
}

// The fixture has a 32-byte digest and at most
// two nodes, one input and a four-byte name. Include the loop exit.
#[kani::proof]
#[kani::unwind(33)]
fn validate_node_bounds_is_deterministic() {
    let parts = with_digest(valid_parts_with_nodes(vec![
        nop_node_with_next(0, 1),
        finish_node(1, 0),
    ]));
    let r1 = validate_node_bounds(&parts);
    let r2 = validate_node_bounds(&parts);
    // The only successful value is unit. Both calls must return it.
    assert!(r1.is_ok() && r2.is_ok());
    std::mem::forget((r1, r2, parts));
}

// The fixture has a 32-byte digest and at most
// two nodes, one input and a four-byte name. Include the loop exit.
#[kani::proof]
#[kani::unwind(33)]
fn validate_resource_contract_is_deterministic() {
    let parts = with_digest(valid_parts());
    let r1 = validate_resource_contract(&parts);
    let r2 = validate_resource_contract(&parts);
    // The only successful value is unit. Both calls must return it.
    assert!(r1.is_ok() && r2.is_ok());
    std::mem::forget((r1, r2, parts));
}
