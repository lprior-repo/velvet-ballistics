#![forbid(unsafe_code)]

// Digest checks only return () or a mismatch containing a scalar ID.
// Borrow those results so CBMC need not expand recursive drop glue for
// unrelated RecoveryError variants on symbolic inputs.
use core::mem::ManuallyDrop;
use vb_core::{ActionId, StepIdx, WorkflowDigest};

// A mismatch must differ from [1; 32], not just from zero. Remapping the
// one equal value to zero preserves every possible mismatching digest.
fn differing_digest() -> WorkflowDigest {
    let bytes: [u8; 32] = kani::any();
    WorkflowDigest::from_bytes(if bytes == [1; 32] { [0; 32] } else { bytes })
}

// Nonempty checks compare 32 digest bytes via memcmp. Its 32 iterations
// plus the exit check also cover the longest 19-entry slice traversal.
#[kani::proof]
#[kani::unwind(33)]
fn kani_check_action_abi_fail_fast() {
    use crate::recovery::recover::check_action_abi_digests;
    use crate::recovery::types::RecoveryError;

    let a1 = ActionId::new(1);
    let a2 = ActionId::new(2);
    let a3 = ActionId::new(3);
    let d_ok = WorkflowDigest::from_bytes([1u8; 32]);
    let d_bad = differing_digest();

    let entries: [(ActionId, WorkflowDigest, WorkflowDigest); 3] =
        [(a1, d_ok, d_ok), (a2, d_ok, d_bad), (a3, d_ok, d_bad)];

    let result = ManuallyDrop::new(check_action_abi_digests(&entries));
    match result.as_ref() {
        Err(e) => {
            let RecoveryError::ActionAbiMismatch { action_id } = e else {
                kani::assert(false, "expected ActionAbiMismatch error variant");
                return;
            };
            kani::assert(*action_id == a2, "first mismatch is a2");
        }
        Ok(()) => kani::assert(false, "should return Err, not Ok"),
    }
}

#[kani::proof]
#[kani::unwind(33)]
fn kani_check_policy_fail_fast() {
    use crate::recovery::recover::check_policy_digests;
    use crate::recovery::types::RecoveryError;

    let s1 = StepIdx::new(1);
    let s2 = StepIdx::new(2);
    let s3 = StepIdx::new(3);
    let d_ok = WorkflowDigest::from_bytes([1u8; 32]);
    let d_bad = differing_digest();

    let entries: [(StepIdx, WorkflowDigest, WorkflowDigest); 3] =
        [(s1, d_ok, d_ok), (s2, d_ok, d_bad), (s3, d_ok, d_bad)];

    let result = ManuallyDrop::new(check_policy_digests(&entries));
    match result.as_ref() {
        Err(e) => {
            let RecoveryError::PolicyDigestMismatch { step } = e else {
                kani::assert(false, "expected PolicyDigestMismatch error variant");
                return;
            };
            kani::assert(*step == s2, "first mismatch is s2");
        }
        Ok(()) => kani::assert(false, "should return Err, not Ok"),
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_check_action_abi_empty() {
    use crate::recovery::recover::check_action_abi_digests;

    let entries: [(ActionId, WorkflowDigest, WorkflowDigest); 0] = [];
    let result = ManuallyDrop::new(check_action_abi_digests(&entries));
    kani::assert(result.is_ok(), "empty ABI list should return Ok");
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_check_policy_empty() {
    use crate::recovery::recover::check_policy_digests;

    let entries: [(StepIdx, WorkflowDigest, WorkflowDigest); 0] = [];
    let result = check_policy_digests(&entries);
    kani::assert(result.is_ok(), "empty policy list should return Ok");
}

#[kani::proof]
#[kani::unwind(33)]
fn kani_check_action_abi_all_match() {
    use crate::recovery::recover::check_action_abi_digests;

    let d = WorkflowDigest::from_bytes([0xAB; 32]);
    let entries: [(ActionId, WorkflowDigest, WorkflowDigest); 4] = [
        (ActionId::new(1), d, d),
        (ActionId::new(2), d, d),
        (ActionId::new(3), d, d),
        (ActionId::new(4), d, d),
    ];

    let result = ManuallyDrop::new(check_action_abi_digests(&entries));
    kani::assert(result.is_ok(), "all-matching ABI list should return Ok");
}

#[kani::proof]
#[kani::unwind(33)]
fn kani_check_policy_all_match() {
    use crate::recovery::recover::check_policy_digests;

    let d = WorkflowDigest::from_bytes([0xCD; 32]);
    let entries: [(StepIdx, WorkflowDigest, WorkflowDigest); 4] = [
        (StepIdx::new(1), d, d),
        (StepIdx::new(2), d, d),
        (StepIdx::new(3), d, d),
        (StepIdx::new(4), d, d),
    ];

    let result = ManuallyDrop::new(check_policy_digests(&entries));
    kani::assert(result.is_ok(), "all-matching policy list should return Ok");
}

#[kani::proof]
#[kani::unwind(33)]
fn kani_check_action_abi_mismatch_last() {
    use crate::recovery::recover::check_action_abi_digests;
    use crate::recovery::types::RecoveryError;

    let d_ok = WorkflowDigest::from_bytes([1u8; 32]);
    let d_bad = differing_digest();

    let entries: [(ActionId, WorkflowDigest, WorkflowDigest); 3] = [
        (ActionId::new(1), d_ok, d_ok),
        (ActionId::new(2), d_ok, d_ok),
        (ActionId::new(3), d_ok, d_bad),
    ];

    let result = ManuallyDrop::new(check_action_abi_digests(&entries));
    match result.as_ref() {
        Err(e) => {
            let RecoveryError::ActionAbiMismatch { action_id } = e else {
                kani::assert(false, "expected ActionAbiMismatch");
                return;
            };
            kani::assert(*action_id == ActionId::new(3), "mismatch is in last entry");
        }
        Ok(()) => kani::assert(false, "should return Err"),
    }
}

#[kani::proof]
#[kani::unwind(33)]
fn kani_check_policy_mismatch_last() {
    use crate::recovery::recover::check_policy_digests;
    use crate::recovery::types::RecoveryError;

    let d_ok = WorkflowDigest::from_bytes([1u8; 32]);
    let d_bad = differing_digest();

    let entries: [(StepIdx, WorkflowDigest, WorkflowDigest); 3] = [
        (StepIdx::new(1), d_ok, d_ok),
        (StepIdx::new(2), d_ok, d_ok),
        (StepIdx::new(3), d_ok, d_bad),
    ];

    let result = ManuallyDrop::new(check_policy_digests(&entries));
    match result.as_ref() {
        Err(e) => {
            let RecoveryError::PolicyDigestMismatch { step } = e else {
                kani::assert(false, "expected PolicyDigestMismatch");
                return;
            };
            kani::assert(*step == StepIdx::new(3), "mismatch is in last entry");
        }
        Ok(()) => kani::assert(false, "should return Err"),
    }
}

// The original generator covers lengths 0..=19. The array avoids growing a
// symbolic Vec and the digest bound above covers every element plus the exit check.
#[kani::proof]
#[kani::unwind(33)]
fn kani_check_action_abi_no_panic() {
    use crate::recovery::recover::check_action_abi_digests;
    use crate::recovery::types::RecoveryError;

    let entries: [(ActionId, WorkflowDigest, WorkflowDigest); 19] = kani::any();
    let count = kani::any::<usize>() % 20;
    let slice = &entries[..count];
    let first = slice
        .iter()
        .find(|(_, expected, actual)| expected != actual);
    let result = ManuallyDrop::new(check_action_abi_digests(slice));
    match (first, result.as_ref()) {
        (None, Ok(())) => {}
        (Some((id, _, _)), Err(RecoveryError::ActionAbiMismatch { action_id })) => {
            assert_eq!(id, action_id)
        }
        _ => panic!("unexpected first-mismatch decision"),
    }
}

// The original generator covers lengths 0..=19. The array avoids growing a
// symbolic Vec and the digest bound above covers every element plus the exit check.
#[kani::proof]
#[kani::unwind(33)]
fn kani_check_policy_no_panic() {
    use crate::recovery::recover::check_policy_digests;
    use crate::recovery::types::RecoveryError;

    let entries: [(StepIdx, WorkflowDigest, WorkflowDigest); 19] = kani::any();
    let count = kani::any::<usize>() % 20;
    let slice = &entries[..count];
    let first = slice
        .iter()
        .find(|(_, expected, actual)| expected != actual);
    let result = ManuallyDrop::new(check_policy_digests(slice));
    match (first, result.as_ref()) {
        (None, Ok(())) => {}
        (Some((id, _, _)), Err(RecoveryError::PolicyDigestMismatch { step })) => {
            assert_eq!(id, step)
        }
        _ => panic!("unexpected first-mismatch decision"),
    }
}

// Bound the first mismatch to two independent pairs with arbitrary IDs
// and digests. Native checks exercise every prefix up to 19.
#[kani::proof]
#[kani::unwind(33)]
fn kani_check_action_abi_first_of_two() {
    use crate::recovery::recover::check_action_abi_digests;
    use crate::recovery::types::RecoveryError;

    let entries: [(ActionId, WorkflowDigest, WorkflowDigest); 2] = kani::any();
    let [a, b] = &entries;
    let first = if a.1 != a.2 {
        Some(a.0)
    } else if b.1 != b.2 {
        Some(b.0)
    } else {
        None
    };
    let result = ManuallyDrop::new(check_action_abi_digests(&entries));
    kani::cover!(first.is_none(), "all match");
    kani::cover!(a.1 == a.2 && b.1 != b.2, "second mismatch");
    kani::cover!(a.1 != a.2 && b.1 != b.2 && a.0 != b.0, "first wins");
    match (first, result.as_ref()) {
        (None, Ok(())) => {}
        (Some(id), Err(RecoveryError::ActionAbiMismatch { action_id })) => {
            assert!(id == *action_id)
        }
        _ => panic!("unexpected first-mismatch decision"),
    }
}

// Bound the first mismatch to two independent pairs with arbitrary IDs
// and digests. Native checks exercise every prefix up to 19.
#[kani::proof]
#[kani::unwind(33)]
fn kani_check_policy_first_of_two() {
    use crate::recovery::recover::check_policy_digests;
    use crate::recovery::types::RecoveryError;

    let entries: [(StepIdx, WorkflowDigest, WorkflowDigest); 2] = kani::any();
    let [a, b] = &entries;
    let first = if a.1 != a.2 {
        Some(a.0)
    } else if b.1 != b.2 {
        Some(b.0)
    } else {
        None
    };
    let result = ManuallyDrop::new(check_policy_digests(&entries));
    kani::cover!(first.is_none(), "all match");
    kani::cover!(a.1 == a.2 && b.1 != b.2, "second mismatch");
    kani::cover!(a.1 != a.2 && b.1 != b.2 && a.0 != b.0, "first wins");
    match (first, result.as_ref()) {
        (None, Ok(())) => {}
        (Some(id), Err(RecoveryError::PolicyDigestMismatch { step })) => {
            assert!(id == *step)
        }
        _ => panic!("unexpected first-mismatch decision"),
    }
}
