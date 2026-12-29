#![forbid(unsafe_code)]

use vb_core::{ActionId, StepIdx, WorkflowDigest};
use vb_storage::recovery::{RecoveryError, check_action_abi_digests, check_policy_digests};

// The Kani checks vary all digest bytes on short slices. Exercise the longer
// prefixes too, including two mismatches so that reporting the last one fails.
#[test]
fn digest_lists_report_the_first_mismatch_through_nineteen_entries() {
    for len in 0..=19_u16 {
        for first in 0..=len {
            for byte in 0..32 {
                let mut actions = Vec::new();
                let mut policies = Vec::new();
                for i in 0..len {
                    let original = [i.to_le_bytes()[0]; 32];
                    let mut found = original;
                    if i == first || i == first + 1 {
                        found[byte] ^= 0x80;
                    }
                    let expected = WorkflowDigest::from_bytes(original);
                    let actual = WorkflowDigest::from_bytes(found);
                    actions.push((ActionId::new(100 + i), expected, actual));
                    policies.push((StepIdx::new(200 + i), expected, actual));
                }
                let abi = check_action_abi_digests(&actions);
                let policy = check_policy_digests(&policies);
                if first == len {
                    assert!(abi.is_ok());
                    assert!(policy.is_ok());
                } else {
                    assert!(
                        matches!(abi, Err(RecoveryError::ActionAbiMismatch { action_id })
                        if action_id == ActionId::new(100 + first))
                    );
                    assert!(
                        matches!(policy, Err(RecoveryError::PolicyDigestMismatch { step })
                        if step == StepIdx::new(200 + first))
                    );
                }
            }
        }
    }
}
