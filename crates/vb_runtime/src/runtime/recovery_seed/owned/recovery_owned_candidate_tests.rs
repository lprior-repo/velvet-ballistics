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
        assert_eq!(hex.len() % 2, 0);
        let bytes = hex
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| -> Result<u8, Box<dyn std::error::Error>> {
                Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let plan = vb_core::workflow::try_from_parts_detected(postcard::from_bytes(&bytes)?)?;
        assert_eq!(
            vb_storage::recovery::is_owned_for_each_contract(&plan),
            owned_contract
        );
        assert!(!vb_storage::recovery::is_owned_input_replay_contract(
            &plan,
            retained.initial_inputs(),
            None
        ));
        assert_eq!(is_owned_replay_candidate(&plan, &retained, None), candidate);
    }
    Ok(())
}
