use super::*;
use proptest::prelude::*;
use vb_core::value::SlotValue;

fn scalar() -> impl Strategy<Value = SlotValue> {
    prop_oneof![
        Just(SlotValue::Null),
        any::<bool>().prop_map(SlotValue::Bool),
        any::<i64>().prop_map(SlotValue::I64),
    ]
}

proptest! {
    /// The bytes that are stored and hashed are the value and nothing else.
    #[test]
    fn a_completion_value_is_stored_whole(value in scalar(), slot: u16) {
        let output = ActionOutputReady {
            output_slot: SlotIdx::new(slot),
            value,
            taint: Taint::Clean,
            encoded_len: 0,
        };
        let bytes = encode_completion_value(&output)?;
        let (read, rest) = postcard::take_from_bytes::<SlotValue>(&bytes)?;
        prop_assert_eq!(read, value);
        prop_assert!(rest.is_empty());
        let counted = postcard::serialize_with_flavor(
            &value,
            postcard::ser_flavors::Size::default(),
        )?;
        prop_assert_eq!(bytes.len(), counted);
    }

    /// A length is taken as it is or refused, never cut.
    #[test]
    fn an_encoded_length_is_exact(len: usize, max: u32) {
        match encoded_len_u32(len, max) {
            Ok(taken) => prop_assert_eq!(u64::from(taken), u64::try_from(len)?),
            Err(error) => {
                prop_assert!(u64::try_from(len)? > u64::from(u32::MAX));
                prop_assert_eq!(
                    error,
                    RuntimeError::ActionOutputTooLarge { size: u32::MAX, max }
                );
            }
        }
    }

    /// Every retry is due its whole delay after it was written.
    #[test]
    fn a_retry_is_due_after_its_whole_delay(wall_ms: u64, delay_ms: u64) {
        let now = std::time::Instant::now();
        let (times, deadline) = crate::shard::helpers::timer::with_test_time(
            now,
            Some(wall_ms),
            || (Shard::retry_timer_times(delay_ms), Shard::retry_timer_deadline(delay_ms)),
        );
        let due = u128::from(wall_ms) + u128::from(delay_ms);
        match times {
            Ok((written, at)) => {
                prop_assert_eq!(written, wall_ms);
                prop_assert_eq!(u128::from(at), due);
            }
            Err(error) => {
                prop_assert_eq!(error, RuntimeError::InvalidTimerFire);
                prop_assert!(due > u128::from(u64::MAX));
            }
        }
        if let Ok(deadline) = deadline {
            prop_assert_eq!(deadline.duration_since(now).as_millis(), u128::from(delay_ms));
        }
    }
}
