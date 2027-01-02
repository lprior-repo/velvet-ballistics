use super::{DecodeError, Value};
use proptest::prelude::*;
use std::collections::BTreeMap;

fn sample() -> Value {
    let mut record = BTreeMap::new();
    record.insert("a".to_owned(), Value::Int(1));
    record.insert(
        "b".to_owned(),
        Value::Some(Box::new(Value::Str("x".to_owned()))),
    );
    Value::Record(record)
}

#[test]
fn appendix_f_list_example() {
    let expected = [0x09, 0, 0, 0, 1, 0x04, 0, 0, 0, 0, 0, 0, 0, 1];
    let value = Value::List(vec![Value::Int(1)]);
    assert_eq!(value.encode(), expected);
    assert_eq!(value.encoded_len(), 14);
    assert_eq!(Value::decode(&expected), Ok(value));
}

#[test]
fn logical_sizes_match_the_table() {
    assert_eq!(Value::Null.logical_size(), 1);
    assert_eq!(Value::Unit.logical_size(), 1);
    assert_eq!(Value::Bool(true).logical_size(), 1);
    assert_eq!(Value::Int(0).logical_size(), 8);
    assert_eq!(Value::Float(0.0).logical_size(), 8);
    assert_eq!(Value::Instant(0).logical_size(), 8);
    assert_eq!(Value::Str("é".to_owned()).logical_size(), 6);
    assert_eq!(Value::Bytes(vec![1, 2]).logical_size(), 6);
    assert_eq!(
        Value::Tuple(vec![Value::Null, Value::Int(0)]).logical_size(),
        9
    );
    assert_eq!(Value::List(vec![Value::Null]).logical_size(), 5);
    assert_eq!(Value::None.logical_size(), 2);
    assert_eq!(Value::Some(Box::new(Value::Null)).logical_size(), 3);
    assert_eq!(sample().logical_size(), 15);
    let mut dict = BTreeMap::new();
    dict.insert("k".to_owned(), Value::Null);
    assert_eq!(Value::Dict(dict).logical_size(), 10);
}

#[test]
fn decoder_refuses_noncanonical_encodings() {
    let valid = sample().encode();
    let mut trailing = valid.clone();
    trailing.push(0);
    assert_eq!(Value::decode(&trailing), Err(DecodeError::TrailingBytes));
    let short = valid.get(..valid.len().saturating_sub(1)).unwrap_or(&[]);
    assert_eq!(Value::decode(short), Err(DecodeError::Truncated));
    assert_eq!(
        Value::decode(&[0x11, 0, 0, 0, 0, 0, 0, 0, 0]),
        Err(DecodeError::UnknownTag)
    );
    let negative_zero = [0x05, 0x80, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(
        Value::decode(&negative_zero),
        Err(DecodeError::NonCanonicalFloat)
    );
    let infinity = [0x05, 0x7f, 0xf0, 0, 0, 0, 0, 0, 0];
    assert_eq!(
        Value::decode(&infinity),
        Err(DecodeError::NonCanonicalFloat)
    );
}

#[test]
fn decoder_refuses_unsorted_and_duplicate_record_keys() {
    let mut unsorted = vec![0x0b, 0, 0, 0, 2];
    unsorted.extend_from_slice(&Value::Str("b".to_owned()).encode());
    unsorted.extend_from_slice(&Value::Null.encode());
    unsorted.extend_from_slice(&Value::Str("a".to_owned()).encode());
    unsorted.extend_from_slice(&Value::Null.encode());
    assert_eq!(Value::decode(&unsorted), Err(DecodeError::UnsortedKeys));
    let mut duplicate = vec![0x0b, 0, 0, 0, 2];
    for _ in 0..2 {
        duplicate.extend_from_slice(&Value::Str("a".to_owned()).encode());
        duplicate.extend_from_slice(&Value::Null.encode());
    }
    assert_eq!(Value::decode(&duplicate), Err(DecodeError::DuplicateKey));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]
    #[test]
    fn canonical_round_trip(bytes in prop::collection::vec(any::<u8>(), 0..40),
                            text in ".*",
                            int in any::<i64>()) {
        let values = vec![
            Value::Null, Value::Unit, Value::Bool(true), Value::Int(int),
            Value::Float(1.5), Value::Instant(0), Value::Str(text),
            Value::Bytes(bytes.clone()), Value::List(vec![Value::Bytes(bytes)]),
            Value::Tuple(vec![Value::Int(int)]), sample(), Value::None,
            Value::Some(Box::new(Value::Int(int))), Value::Ok(Box::new(Value::Null)),
            Value::Error(Box::new(Value::Str("e".to_owned()))),
            Value::Variant("v".to_owned(), Box::new(Value::Bool(false))),
        ];
        for value in values {
            let encoded = value.encode();
            prop_assert_eq!(u64::try_from(encoded.len()), Ok(value.encoded_len()));
            prop_assert_eq!(Value::decode(&encoded), Ok(value));
        }
    }
}
