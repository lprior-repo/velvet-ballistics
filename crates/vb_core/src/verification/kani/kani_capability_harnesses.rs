#![forbid(unsafe_code)]

use crate::capability::{Capability, CapabilitySet};
use crate::ids::ActionId;

#[cfg(kani)]
mod kani_capability_harnesses {
    use super::*;

    #[kani::proof]
    fn capability_name_grants_harness() {
        let action_id = ActionId::new(7);
        let exact =
            CapabilitySet::from_grants(Box::new([Capability::new("action".into(), action_id)]));
        let prefix =
            CapabilitySet::from_grants(Box::new([Capability::new("action".into(), action_id)]));
        let partial =
            CapabilitySet::from_grants(Box::new([Capability::new("act".into(), action_id)]));
        let sibling =
            CapabilitySet::from_grants(Box::new([Capability::new("storage".into(), action_id)]));
        let wrong_action = CapabilitySet::from_grants(Box::new([Capability::new(
            "action".into(),
            ActionId::new(8),
        )]));
        let required = Capability::new("action".into(), action_id);
        let child_required = Capability::new("action.dispatch".into(), action_id);

        kani::assert(exact.grants(&required), "exact name and action grants");
        kani::assert(
            !prefix.grants(&child_required),
            "parent prefix does not grant child capability",
        );
        kani::assert(
            !partial.grants(&required),
            "partial lexical prefix does not grant",
        );
        kani::assert(!sibling.grants(&required), "sibling name does not grant");
        kani::assert(
            !wrong_action.grants(&required),
            "matching name with wrong action does not grant",
        );
        kani::assert(
            !CapabilitySet::empty().grants(&required),
            "empty set does not grant",
        );
    }

    #[kani::proof]
    fn capability_name_grants_exact_match_case() {
        let action_id = ActionId::new(1);

        let cap = Capability::new("network".into(), action_id);
        let required = Capability::new("network".into(), action_id);
        let set = CapabilitySet::from_grants(Box::new([cap]));

        assert!(set.grants(&required));
    }

    #[kani::proof]
    fn capability_name_rejects_prefix_dot_case() {
        let action_id = ActionId::new(1);

        let cap = Capability::new("network".into(), action_id);
        let required = Capability::new("network.github".into(), action_id);
        let set = CapabilitySet::from_grants(Box::new([cap]));

        assert!(!set.grants(&required));
    }

    #[kani::proof]
    fn capability_name_grants_partial_segment_rejected() {
        let action_id = ActionId::new(1);

        let cap = Capability::new("net".into(), action_id);
        let required = Capability::new("network".into(), action_id);
        let set = CapabilitySet::from_grants(Box::new([cap]));

        assert!(!set.grants(&required));
    }

    #[kani::proof]
    fn capability_name_grants_non_prefix_rejected() {
        let action_id = ActionId::new(1);

        let cap = Capability::new("storage".into(), action_id);
        let required = Capability::new("network".into(), action_id);
        let set = CapabilitySet::from_grants(Box::new([cap]));

        assert!(!set.grants(&required));
    }

    #[kani::proof]
    fn capability_name_empty_grant_rejected() {
        let action_id = ActionId::new(1);

        let cap = Capability::new("".into(), action_id);
        let required = Capability::new("network".into(), action_id);
        let set = CapabilitySet::from_grants(Box::new([cap]));

        assert!(!set.grants(&required));
    }

    #[kani::proof]
    fn capability_name_action_mismatch_rejected() {
        let cap = Capability::new("network".into(), ActionId::new(2));
        let required = Capability::new("network".into(), ActionId::new(1));
        let set = CapabilitySet::from_grants(Box::new([cap]));

        assert!(!set.grants(&required));
    }
}

mod integration_cases {
    use crate::action::{
        IdempotencyViolation, RetrySafety, SideEffect, validate_idempotency_key_ingredients,
        verify_idempotency,
    };
    use crate::capability::{Capability, CapabilitySet};
    use crate::frame::RunFrame;
    use crate::ids::{ActionId, RunId, SlotIdx, StepIdx};
    use crate::value::{SlotValue, Taint};

    #[kani::proof]
    // Two frame entries plus loop exit. Empty keys never read frame contents.
    #[kani::unwind(3)]
    fn kani_idempotency_determinism() {
        // verify_idempotency reads only side_effect and retry_safety. Both remain symbolic.
        let contract = crate::kani_idempotency_gates::symbolic_contract_no_caps();

        let frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 2);
        let frame = match frame {
            Ok(frame) => frame,
            Err(_) => unreachable!("valid frame dimensions"),
        };

        let key_slots: [SlotIdx; 0] = [];
        let r1 = verify_idempotency(&contract, &key_slots, &frame);
        if contract.side_effect == SideEffect::None || contract.retry_safety == RetrySafety::Safe {
            assert!(r1.is_ok());
        } else {
            assert_eq!(
                r1,
                Err(IdempotencyViolation::MissingKey(contract.side_effect))
            );
        }
        let r2 = verify_idempotency(&contract, &key_slots, &frame);
        kani::assert(
            r1 == r2,
            "verify_idempotency must be deterministic for same inputs",
        );
    }

    #[kani::proof]
    // Four initialized slots, four key slots and the exit check.
    #[kani::unwind(5)]
    fn kani_short_circuit_first_error() {
        let frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 4, 4);
        let mut frame = match frame {
            Ok(frame) => frame,
            Err(_) => unreachable!("valid frame dimensions"),
        };

        assert!(
            frame
                .write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(10), Taint::Clean)
                .is_ok()
        );
        assert!(
            frame
                .write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(20), Taint::Secret)
                .is_ok()
        );
        assert!(
            frame
                .write_slot_with_taint(SlotIdx::new(2), SlotValue::I64(30), Taint::Secret)
                .is_ok()
        );
        assert!(
            frame
                .write_slot_with_taint(SlotIdx::new(3), SlotValue::I64(40), Taint::Clean)
                .is_ok()
        );

        let key_slots = [
            SlotIdx::new(0),
            SlotIdx::new(1),
            SlotIdx::new(2),
            SlotIdx::new(3),
        ];

        let result = validate_idempotency_key_ingredients(&key_slots, &frame);
        kani::assert(
            result.is_err(),
            "validate must return Err when any key slot is tainted",
        );

        assert_eq!(result, Err(IdempotencyViolation::SecretInKey(1)));
    }

    #[kani::proof]
    // memcmp compares all six bytes of "target" plus its exit test.
    #[kani::unwind(7)]
    fn kani_capability_grants_monotonicity() {
        let action = ActionId::new(kani::any());
        let required = Capability::new("target".into(), action);

        let set_small =
            CapabilitySet::from_grants(Box::new([Capability::new("target".into(), action)]));
        let was_granted = set_small.grants(&required);
        kani::assert(was_granted, "single grant must match");

        let set_large = CapabilitySet::from_grants(Box::new([
            Capability::new("target".into(), action),
            Capability::new("extra".into(), action),
        ]));
        let still_granted = set_large.grants(&required);
        kani::assert(
            still_granted,
            "adding grants must not remove existing permissions",
        );
    }

    #[kani::proof]
    #[kani::unwind(2)]
    fn kani_empty_set_never_grants() {
        let cap = kani::any::<Capability>();
        let set = CapabilitySet::empty();
        let result = set.grants(&cap);
        kani::assert(!result, "empty capability set must never grant");
    }

    #[kani::proof]
    // memcmp compares all eight bytes of "resource" plus its exit test.
    #[kani::unwind(9)]
    fn kani_different_actions_no_cross_grant() {
        let grant = Capability::new("resource".into(), ActionId::new(1));
        let set = CapabilitySet::from_grants(Box::new([grant]));

        let required = Capability::new("resource".into(), ActionId::new(2));
        kani::assert(
            !set.grants(&required),
            "grant for action 1 must not grant action 2",
        );

        let required_same_name = Capability::new("resource".into(), ActionId::new(1));
        kani::assert(
            set.grants(&required_same_name),
            "grant for action 1 must grant action 1",
        );
    }
}
