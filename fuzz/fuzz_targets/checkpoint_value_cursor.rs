#![no_main]
#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;
use vb_core::value_store::CheckpointWireCursor;
use vb_core::{SlotValue, Taint};

fuzz_target!(|data: &[u8]| {
    // The cursor requires canonical integers. Serde may accept a wider set,
    // so compare both acceptance and consumption to canonical re-encoding.
    let mut value = CheckpointWireCursor::new(data);
    let canonical = postcard::take_from_bytes::<SlotValue>(data)
        .ok()
        .and_then(|(v, rest)| Some((postcard::to_allocvec(&v).ok()?, rest)))
        .filter(|(bytes, rest)| data.strip_prefix(bytes.as_slice()) == Some(*rest));
    assert_eq!(value.value().is_ok(), canonical.is_some());
    if let Some((_, rest)) = canonical {
        assert_eq!(value.remaining(), rest);
    }
    let mut marker = CheckpointWireCursor::new(data);
    let decoded = postcard::take_from_bytes::<Taint>(data).ok();
    let valid = decoded.filter(|(_, rest)| rest.len().checked_add(1) == Some(data.len()));
    assert_eq!(marker.taint().is_ok(), valid.is_some());
    if let Some((_, rest)) = valid {
        assert_eq!(marker.remaining(), rest);
    }
});
