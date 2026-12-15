use super::scan::{CheckpointShape, preflight_checkpoint};
use super::{CheckpointTransportBudget, CheckpointTransportError as Error, CheckpointWireCursor};
use crate::ids::SymbolId;
use crate::value::{SlotValue, Taint};
use crate::value_store::{ObjectField, ValueStoreCheckpointV1};

const MAX_BLOB: usize = 16_777_216;
const U64_MAX_VARINT: [u8; 10] = [0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01];
const ONES_VARINT: [u8; 10] = [0x81, 0x81, 0x81, 0x81, 0x81, 0x81, 0x81, 0x81, 0x81, 0x01];

fn push_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let [low, ..] = value.to_le_bytes();
        let byte = low & 127;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 128);
    }
}

fn encode_scalar<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, String> {
    postcard::to_allocvec(value).map_err(|err| err.to_string())
}

fn preflight(bytes: &[u8], shape: CheckpointShape) -> Result<(), Error> {
    let mut cursor = CheckpointWireCursor::new(bytes);
    let mut budget =
        CheckpointTransportBudget::new(67_108_864, 16_777_216).map_err(|_| Error::InvalidLimit)?;
    preflight_checkpoint(&mut cursor, &mut budget, shape)
}

fn small_checkpoint(max_arena_entries: u64) -> ValueStoreCheckpointV1 {
    ValueStoreCheckpointV1 {
        symbols: vec![Box::<str>::from("ab")],
        lists: vec![Box::<[SlotValue]>::from(vec![
            SlotValue::Null,
            SlotValue::Null,
        ])],
        list_taints: vec![Box::<[Taint]>::from(vec![Taint::Clean, Taint::Clean])],
        objects: vec![Box::<[ObjectField]>::from(vec![ObjectField::clean(
            SymbolId::new(0),
            SlotValue::Null,
        )])],
        blobs: vec![bytes::Bytes::from_static(b"\xff")],
        max_arena_entries,
    }
}

fn malformed_preflight(value: &[u8], taint: u8) -> Vec<u8> {
    let mut wire = vec![0_u8, 1, 1];
    wire.extend_from_slice(value);
    wire.push(1);
    wire.push(1);
    wire.push(taint);
    wire.push(0);
    wire.push(0);
    wire.push(8);
    wire
}

#[test]
fn unsigned_width_guards() -> Result<(), String> {
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x01]).unsigned(0),
        Err(Error::InvalidLimit)
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x01]).unsigned(65),
        Err(Error::InvalidLimit)
    );
    check_assert_eq!(CheckpointWireCursor::new(&[0x01]).unsigned(1), Ok(1));
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x02]).unsigned(65),
        Err(Error::InvalidLimit)
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&U64_MAX_VARINT).unsigned(64),
        Ok(u64::MAX)
    );
    Ok(())
}

#[test]
fn unsigned_multi_byte_values() -> Result<(), String> {
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x81, 0x01]).unsigned(64),
        Ok(129)
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x82, 0x01]).unsigned(64),
        Ok(130)
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0xAC, 0x02]).unsigned(64),
        Ok(300)
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&ONES_VARINT).unsigned(64),
        Ok(0x8102040810204081)
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x81; 10]).unsigned(64),
        Err(Error::Malformed("integer_overflow"))
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x82; 10]).unsigned(64),
        Err(Error::Malformed("integer_overflow"))
    );
    check_assert_eq!(CheckpointWireCursor::new(&[0x02]).unsigned(64), Ok(2));
    Ok(())
}

#[test]
fn unsigned_termination_and_width() -> Result<(), String> {
    check_assert_eq!(CheckpointWireCursor::new(&[0x00]).unsigned(64), Ok(0));
    check_assert_eq!(
        CheckpointWireCursor::new(&[]).unsigned(64),
        Err(Error::Malformed("truncated"))
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x80, 0x00]).unsigned(64),
        Err(Error::Malformed("noncanonical_integer"))
    );
    let mut zero_tail = vec![0x80_u8; 9];
    zero_tail.push(0x00);
    check_assert_eq!(
        CheckpointWireCursor::new(&zero_tail).unsigned(64),
        Err(Error::Malformed("noncanonical_integer"))
    );
    check_assert_eq!(CheckpointWireCursor::new(&[0x01]).unsigned(8), Ok(1));
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x81, 0x01]).unsigned(1),
        Err(Error::Malformed("integer_overflow"))
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x81, 0x81, 0x01]).unsigned(8),
        Err(Error::Malformed("integer_overflow"))
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x80, 0x02]).unsigned(7),
        Err(Error::Malformed("integer_overflow"))
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0xFF, 0x01]).unsigned(8),
        Ok(255)
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x80, 0x02]).unsigned(8),
        Err(Error::Malformed("integer_width"))
    );
    Ok(())
}

#[test]
fn length_bounds() -> Result<(), String> {
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x08]).length(8, "symbols"),
        Ok(8)
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x09]).length(8, "symbols"),
        Err(Error::Bound("symbols"))
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x00]).length(8, "symbols"),
        Ok(0)
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x09]).length(usize::MAX, "symbol_bytes"),
        Ok(9)
    );
    Ok(())
}

#[test]
fn take_and_matching() -> Result<(), String> {
    let mut cursor = CheckpointWireCursor::new(&[0x01, 0x02]);
    check_assert_eq!(cursor.take(1), Ok(&[0x01][..]));
    check_assert_eq!(cursor.remaining(), &[0x02][..]);
    let mut cursor = CheckpointWireCursor::new(&[0x01]);
    check_assert_eq!(cursor.take(2), Err(Error::Malformed("truncated")));
    let mut cursor = CheckpointWireCursor::new(&[0x61, 0x62]);
    check_assert_eq!(cursor.matching(&[0x61, 0x62]), Ok(()));
    let mut cursor = CheckpointWireCursor::new(&[0x61, 0x63]);
    check_assert_eq!(
        cursor.matching(&[0x61, 0x62]),
        Err(Error::Malformed("authority_bytes"))
    );
    let mut cursor = CheckpointWireCursor::new(&[0x61, 0x61]);
    check_assert_eq!(
        cursor.matching(&[0x61, 0x62]),
        Err(Error::Malformed("authority_bytes"))
    );
    let mut cursor = CheckpointWireCursor::new(&[0x61]);
    check_assert_eq!(
        cursor.matching(&[0x61, 0x62]),
        Err(Error::Malformed("truncated"))
    );
    Ok(())
}

#[test]
fn taint_envelope() -> Result<(), String> {
    for raw in 0_u32..=4 {
        let mut wire = Vec::new();
        push_varint(&mut wire, u64::from(raw));
        check_assert_eq!(CheckpointWireCursor::new(&wire).taint(), Ok(()));
    }
    let mut wire = Vec::new();
    push_varint(&mut wire, 5);
    check_assert_eq!(
        CheckpointWireCursor::new(&wire).taint(),
        Err(Error::Malformed("taint"))
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[]).taint(),
        Err(Error::Malformed("truncated"))
    );
    Ok(())
}

#[test]
fn value_scalar_arms() -> Result<(), String> {
    check_assert_eq!(CheckpointWireCursor::new(&[0x00]).value(), Ok(()));
    check_assert_eq!(CheckpointWireCursor::new(&[0x01, 0x00]).value(), Ok(()));
    check_assert_eq!(CheckpointWireCursor::new(&[0x01, 0x01]).value(), Ok(()));
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x01, 0x02]).value(),
        Err(Error::Malformed("bool"))
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x01]).value(),
        Err(Error::Malformed("truncated"))
    );
    check_assert_eq!(CheckpointWireCursor::new(&[0x02, 0x01]).value(), Ok(()));
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x02]).value(),
        Err(Error::Malformed("truncated"))
    );
    check_assert_eq!(CheckpointWireCursor::new(&[0x07, 0x01]).value(), Ok(()));
    check_assert_eq!(CheckpointWireCursor::new(&[0x04, 0x00]).value(), Ok(()));
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x05, 0xAC, 0x02]).value(),
        Ok(())
    );
    check_assert_eq!(CheckpointWireCursor::new(&[0x06, 0x00]).value(), Ok(()));
    Ok(())
}

#[test]
fn value_f64_and_unknown_tags() -> Result<(), String> {
    let mut finite = vec![0x03_u8];
    finite.extend_from_slice(&1.5_f64.to_le_bytes());
    check_assert_eq!(CheckpointWireCursor::new(&finite).value(), Ok(()));
    let mut nan = vec![0x03_u8];
    nan.extend_from_slice(&f64::NAN.to_le_bytes());
    check_assert_eq!(
        CheckpointWireCursor::new(&nan).value(),
        Err(Error::Malformed("f64"))
    );
    let mut infinite = vec![0x03_u8];
    infinite.extend_from_slice(&f64::INFINITY.to_le_bytes());
    check_assert_eq!(
        CheckpointWireCursor::new(&infinite).value(),
        Err(Error::Malformed("f64"))
    );
    let mut short = vec![0x03_u8];
    short.extend_from_slice(&[0; 7]);
    check_assert_eq!(
        CheckpointWireCursor::new(&short).value(),
        Err(Error::Malformed("truncated"))
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x08]).value(),
        Err(Error::Malformed("slot_value"))
    );
    check_assert_eq!(
        CheckpointWireCursor::new(&[0x40]).value(),
        Err(Error::Malformed("slot_value"))
    );
    Ok(())
}

#[test]
fn wire_matches_postcard_encoding() -> Result<(), String> {
    check_assert_eq!(encode_scalar(&129_u64)?, vec![0x81_u8, 0x01]);
    check_assert_eq!(encode_scalar(&SlotValue::Null)?, vec![0x00_u8]);
    check_assert_eq!(encode_scalar(&SlotValue::Bool(true))?, vec![0x01_u8, 0x01]);
    check_assert_eq!(encode_scalar(&Taint::Secret)?, vec![0x02_u8]);
    check_assert_eq!(encode_scalar(&1.5_f64)?, 1.5_f64.to_le_bytes().to_vec());
    check_assert_eq!(encode_scalar(&SlotValue::I64(-1))?, vec![0x02_u8, 0x01_u8]);
    check_assert_eq!(encode_scalar(&SymbolId::new(300))?, vec![0xAC_u8, 0x02]);
    Ok(())
}

#[test]
fn preflight_shape_guards() -> Result<(), String> {
    let bytes = encode_scalar(&small_checkpoint(8))?;
    check_assert_eq!(
        preflight(
            &bytes,
            CheckpointShape {
                arena_entries: 8,
                blob_bytes: MAX_BLOB
            }
        ),
        Ok(())
    );
    check_assert_eq!(
        preflight(
            &bytes,
            CheckpointShape {
                arena_entries: 0,
                blob_bytes: MAX_BLOB
            }
        ),
        Err(Error::InvalidLimit)
    );
    check_assert_eq!(
        preflight(
            &bytes,
            CheckpointShape {
                arena_entries: 65_536,
                blob_bytes: MAX_BLOB
            }
        ),
        Err(Error::InvalidLimit)
    );
    check_assert_eq!(
        preflight(
            &bytes,
            CheckpointShape {
                arena_entries: 8,
                blob_bytes: MAX_BLOB.saturating_add(1)
            }
        ),
        Err(Error::InvalidLimit)
    );
    let big = encode_scalar(&small_checkpoint(65_535))?;
    check_assert_eq!(
        preflight(
            &big,
            CheckpointShape {
                arena_entries: 65_535,
                blob_bytes: MAX_BLOB
            }
        ),
        Ok(())
    );
    Ok(())
}

#[test]
fn preflight_arena_bounds() -> Result<(), String> {
    let eight = encode_scalar(&small_checkpoint(8))?;
    check_assert_eq!(
        preflight(
            &eight,
            CheckpointShape {
                arena_entries: 8,
                blob_bytes: MAX_BLOB
            }
        ),
        Ok(())
    );
    let four = encode_scalar(&small_checkpoint(4))?;
    check_assert_eq!(
        preflight(
            &four,
            CheckpointShape {
                arena_entries: 4,
                blob_bytes: MAX_BLOB
            }
        ),
        Ok(())
    );
    check_assert_eq!(
        preflight(
            &eight,
            CheckpointShape {
                arena_entries: 3,
                blob_bytes: MAX_BLOB
            }
        ),
        Err(Error::Bound("arena_total"))
    );
    let seven = encode_scalar(&small_checkpoint(7))?;
    check_assert_eq!(
        preflight(
            &seven,
            CheckpointShape {
                arena_entries: 8,
                blob_bytes: MAX_BLOB
            }
        ),
        Err(Error::Bound("arena_cap"))
    );
    Ok(())
}

#[test]
fn preflight_taint_count_matches_lists() -> Result<(), String> {
    let wire = [
        0x00, 0x02, 0x01, 0x00, 0x01, 0x00, 0x01, 0x01, 0x00, 0x00, 0x00, 0x08,
    ];
    check_assert_eq!(
        preflight(
            &wire,
            CheckpointShape {
                arena_entries: 8,
                blob_bytes: MAX_BLOB
            }
        ),
        Err(Error::Bound("list_taints"))
    );
    Ok(())
}

#[test]
fn preflight_truncation_sweep() -> Result<(), String> {
    let bytes = encode_scalar(&small_checkpoint(8))?;
    let shape = CheckpointShape {
        arena_entries: 8,
        blob_bytes: MAX_BLOB,
    };
    check_assert_eq!(preflight(&bytes, shape), Ok(()));
    for end in 0..bytes.len() {
        check_condition!(
            preflight(bytes.get(..end).ok_or("prefix")?, shape).is_err(),
            "prefix of {end} bytes passed"
        );
    }
    Ok(())
}

#[test]
fn preflight_malformed_envelopes() -> Result<(), String> {
    let shape = CheckpointShape {
        arena_entries: 8,
        blob_bytes: MAX_BLOB,
    };
    check_assert_eq!(
        preflight(&malformed_preflight(&[0x09], 0), shape),
        Err(Error::Malformed("slot_value"))
    );
    let mut nan = vec![0x03_u8];
    nan.extend_from_slice(&f64::NAN.to_le_bytes());
    check_assert_eq!(
        preflight(&malformed_preflight(&nan, 0), shape),
        Err(Error::Malformed("f64"))
    );
    check_assert_eq!(
        preflight(&malformed_preflight(&[0x01, 0x02], 0), shape),
        Err(Error::Malformed("bool"))
    );
    check_assert_eq!(
        preflight(&malformed_preflight(&[0x00], 5), shape),
        Err(Error::Malformed("taint"))
    );
    Ok(())
}

fn edge_work_wire(lists: u16, list_len: u16, taints: u16, objects: u16, obj_len: u16) -> Vec<u8> {
    let mut wire = Vec::new();
    push_varint(&mut wire, 0);
    push_varint(&mut wire, u64::from(lists));
    for _ in 0..lists {
        push_varint(&mut wire, u64::from(list_len));
        wire.extend(std::iter::repeat_n(0, usize::from(list_len)));
    }
    push_varint(&mut wire, u64::from(taints));
    for _ in 0..taints {
        push_varint(&mut wire, 1);
        wire.push(0x00);
    }
    push_varint(&mut wire, u64::from(objects));
    for _ in 0..objects {
        push_varint(&mut wire, u64::from(obj_len));
        for _ in 0..obj_len {
            wire.extend_from_slice(&[0; 3]);
        }
    }
    push_varint(&mut wire, 0);
    push_varint(&mut wire, 16);
    wire
}

#[test]
fn lists_edge_work_bounds() -> Result<(), String> {
    let shape = CheckpointShape {
        arena_entries: 16,
        blob_bytes: MAX_BLOB,
    };
    check_assert_eq!(
        preflight(&edge_work_wire(16, 65_535, 0, 0, 0), shape),
        Err(Error::Bound("edge_work"))
    );
    check_assert_eq!(
        preflight(&edge_work_wire(16, 62_500, 0, 0, 0), shape),
        Err(Error::Budget("work"))
    );
    Ok(())
}

#[test]
fn objects_edge_work_bounds() -> Result<(), String> {
    let shape = CheckpointShape {
        arena_entries: 16,
        blob_bytes: MAX_BLOB,
    };
    check_assert_eq!(
        preflight(&edge_work_wire(15, 65_400, 15, 1, 10_000), shape),
        Err(Error::Bound("edge_work"))
    );
    check_assert_eq!(
        preflight(&edge_work_wire(16, 61_250, 16, 1, 10_000), shape),
        Err(Error::Budget("work"))
    );
    Ok(())
}
