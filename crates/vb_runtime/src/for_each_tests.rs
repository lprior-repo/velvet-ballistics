use super::*;
use crate::test_harness::{iterator_state_in_slot, list_in_slot};
use vb_core::value_store::ValueStore;

fn fresh_frame() -> Result<RunFrame, proptest::test_runner::TestCaseError> {
    crate::test_harness::fresh_frame(4, 8)
}

include!("for_each_tests/for_each_core.rs");
include!("for_each_tests/for_each_phase22.rs");
include!("for_each_tests/for_each_rp016.rs");

proptest::proptest! {
    #[test]
    fn iterator_tokens_and_empty_sentinel(source: u32, cursor: u32, malformed: i64) {
        let slot = SlotIdx::new(0);
        let source_token = SlotValue::I64(i64::from(source));
        let cursor_token = SlotValue::I64(i64::from(cursor));
        for (items, expected) in [
            (vec![], Ok(None)),
            (vec![source_token, cursor_token], Ok(Some((source, usize::try_from(cursor)?)))),
            (vec![source_token], Err(())),
            (vec![source_token, cursor_token, SlotValue::Null], Err(())),
            (vec![SlotValue::Null, cursor_token], Err(())),
            (vec![source_token, SlotValue::I64(malformed | i64::MIN)], Err(())),
            (vec![SlotValue::I64(i64::from(source) + (1i64 << 32)), cursor_token], Err(())),
        ] {
            let mut frame = fresh_frame()?;
            let mut store = ValueStore::new();
            list_in_slot(&mut frame, &mut store, slot, items)?;
            let actual = super::decode_for_each_advance_state(&frame, &store, slot)
                .map(|seed| seed.map(|s| (s.source_id.get(), s.cursor))).map_err(|_| ());
            proptest::prop_assert_eq!(actual, expected);
        }
    }
}
