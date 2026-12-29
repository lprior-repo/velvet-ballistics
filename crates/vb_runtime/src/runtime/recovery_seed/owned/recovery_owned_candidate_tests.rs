use super::is_owned_replay_candidate;
use crate::recovery::RecoveredRetainedInputs;

#[test]
fn immediate_retry_is_an_independent_owned_replay_route() -> Result<(), Box<dyn std::error::Error>>
{
    let retained = RecoveredRetainedInputs::empty();
    for (hex, owned_contract, candidate) in [
        (
            include_str!("../../../../tests/fixtures/checkpoint/retry_now.hex"),
            false,
            true,
        ),
        (
            include_str!("../../../../tests/fixtures/checkpoint/retry_later.hex"),
            false,
            false,
        ),
        (
            include_str!("../../../../tests/fixtures/checkpoint/wait.hex"),
            false,
            false,
        ),
        (
            include_str!("../../../../tests/fixtures/checkpoint/serial_loop.hex"),
            true,
            true,
        ),
    ] {
        let hex = hex.split_whitespace().collect::<String>();
        check_assert_eq!(hex.len() % 2, 0);
        let bytes = hex
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| -> Result<u8, Box<dyn std::error::Error>> {
                Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let plan = vb_core::workflow::try_from_parts_detected(postcard::from_bytes(&bytes)?)?;
        check_assert_eq!(
            vb_storage::recovery::is_owned_for_each_contract(&plan),
            owned_contract
        );
        check_condition!(!vb_storage::recovery::is_owned_input_replay_contract(
            &plan,
            retained.initial_inputs(),
            None
        ));
        check_assert_eq!(is_owned_replay_candidate(&plan, &retained, None), candidate);
    }
    Ok(())
}

#[test]
fn only_zero_delay_actions_add_an_owned_route() {
    use super::recovery_owned_candidate::{eligible, immediate};
    for mask in 0u8..16 {
        let controls = mask & 1 != 0;
        let inputs = mask & 2 != 0;
        let seen = mask & 4 != 0;
        let action = mask & 8 != 0;
        for delay in [None, Some(0), Some(1), Some(u64::MAX)] {
            let hit = immediate(action, delay);
            assert_eq!(hit, action && delay == Some(0));
            assert_eq!(
                eligible(controls, inputs, seen || hit),
                mask & 7 != 0 || hit
            );
        }
    }
}
