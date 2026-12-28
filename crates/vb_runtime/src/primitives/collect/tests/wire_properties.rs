use super::super::*;
use proptest::prelude::*;

// Independent unsigned base-128 encoder for the journal's postcard fields.
fn number(mut value: u64, bytes: &mut Vec<u8>) {
    while value >= 128 {
        bytes.push((value.to_le_bytes()[0] & 127) | 128);
        value >>= 7;
    }
    bytes.push(value.to_le_bytes()[0]);
}

proptest! {
    #[test]
    fn finalization_framing(raw: u16) {
        let slot = SlotIdx::new(raw);
        let mut wire = b"VBCF\x01".to_vec();
        number(u64::from(raw), &mut wire);
        prop_assert_eq!(encode_finalization_extra(slot), Ok(wire.clone()));
        let decode = |bytes: &[u8]| decode_finalization_extra(RunId::new(1), slot, None, bytes);
        prop_assert_eq!(decode(&wire), Some(Ok(slot)));
        for (cut, _) in wire.iter().enumerate() {
            let result = decode(&wire[..cut]);
            prop_assert_eq!(result.is_none(), cut < 5);
            prop_assert!(!matches!(result, Some(Ok(_))));
        }
        wire.push(0);
        prop_assert!(matches!(decode(&wire), Some(Err(_))));
    }

    #[test]
    fn page_wire_and_accounting(run: u64, slot: u16, page: u32, prior: Option<bool>,
        total in prop_oneof![Just(u64::MAX), any::<u64>()], start: u64) {
        let run_id = RunId::new(run);
        let collector_slot = SlotIdx::new(slot);
        let current_page = ListId::new(page);
        let state = CollectPaginationState {
            run_id, collector_slot, source: ListId::new(17), current_page,
            cursor: 2, page_size: 3, item_count: 6, limit: 9, time_limit_ms: None,
            start_millis: start,
        };
        let mut wire = Vec::new();
        for field in [run, u64::from(slot), 17, u64::from(page), 2, 3, 6, 9, 0, start] {
            number(field, &mut wire);
        }
        let decode = |bytes: &[u8]| CollectStates::decode_hydrated_state(run_id, collector_slot, None, bytes);
        prop_assert_eq!(decode(&wire), Ok(state));
        for (cut, _) in wire.iter().enumerate() {
            prop_assert!(decode(&wire[..cut]).is_err());
        }
        let mut list = vec![5];
        number(u64::from(page), &mut list);
        prop_assert_eq!(collect_page_from_event_value(run_id, collector_slot, None, Some(&list)), Ok(Some(current_page)));
        let key = (run_id, collector_slot);
        let mut states = CollectStates { total_pages_delivered: total, ..CollectStates::default() };
        if let Some(same) = prior {
            let old = if same { page } else { page ^ 1 };
            states.entries.insert(key, CollectPaginationState { current_page: ListId::new(old), ..state });
        }
        let expected = u128::from(total) + u128::from(prior != Some(true));
        prop_assert_eq!(helpers::updated_pages_total(&states, key, &state).ok(), u64::try_from(expected).ok());
    }

    #[test]
    fn cursor_sum(left: usize, right: usize) {
        let expected = usize::try_from(left as u128 + right as u128).ok();
        prop_assert_eq!(checked_add_usize(left, right, "cursor overflow").ok(), expected);
    }
}
