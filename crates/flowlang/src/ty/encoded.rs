//! Maximum canonical encoding length (specification Appendix F).
//!
//! This is the abstract upper bound used for evaluator work, not JSON text length.
//! `None` means that no finite bound can be established. Arithmetic saturates.
use std::collections::BTreeMap;

use crate::ast::Presence;

use super::text::{PatternLang, TextLanguage, language};
use super::{Alt, Len, Record, Text, Ty};

const COUNT: u64 = 4;
const TAG: u64 = 1;
const NUMBER: u64 = TAG + 8;

pub(crate) fn max_len(ty: &Ty) -> Option<u64> {
    ty.alts.iter().try_fold(0_u64, |largest, alt| {
        alt_len(alt).map(|size| largest.max(size))
    })
}

fn alt_len(alt: &Alt) -> Option<u64> {
    match alt {
        Alt::Top | Alt::Pending(_) => None,
        Alt::Null | Alt::Unit | Alt::Bool(_) => Some(TAG),
        Alt::Int { ranges, .. } | Alt::Instant { ranges, .. } => {
            (!ranges.is_empty()).then_some(NUMBER)
        }
        Alt::Float { ranges, .. } => (!ranges.is_empty()).then_some(NUMBER),
        Alt::Str { text, len } => {
            text_len(text, len).map(|bytes| TAG.saturating_add(COUNT).saturating_add(bytes))
        }
        Alt::Bytes { len } => {
            max_bound(len).map(|bytes| TAG.saturating_add(COUNT).saturating_add(bytes))
        }
        Alt::List { item, len } => list_len(item, len),
        Alt::Dict { key, value, len } => dict_len(key, value, len),
        Alt::Tuple(items) => sequence_len(items, |ty| max_len(ty)),
        Alt::Record(record) => record_len(record),
        Alt::Option(item) => {
            let payload = max_len(item)?;
            Some(TAG.saturating_add(payload))
        }
        Alt::Result(ok, error) => {
            let ok = max_len(ok)?;
            let error = max_len(error)?;
            Some(TAG.saturating_add(ok.max(error)))
        }
        Alt::Variant(variants) => {
            let mut largest = None;
            for (name, payload) in variants {
                if payload.alts.is_empty() {
                    continue;
                }
                let size = TAG
                    .saturating_add(string_bytes(name.len() as u64))
                    .saturating_add(max_len(payload)?);
                largest = Some(largest.map_or(size, |old: u64| old.max(size)));
            }
            largest
        }
    }
}

fn text_len(text: &Text, len: &Len) -> Option<u64> {
    let compiled = language::<PatternLang>(text, len).ok()?;
    let (min, max) = compiled.byte_lengths().ok()??;
    max?;
    // A literal has one exact size. For other languages the DFA's greatest
    // accepted UTF-8 byte length is the exact maximum, including length bounds.
    if matches!(text, Text::Literal(_)) {
        let literal = match text {
            Text::Literal(text) => text,
            _ => return None,
        };
        (len.contains(literal.len() as u64)).then_some(literal.len() as u64)
    } else {
        (compiled.byte_lengths().ok()?.is_some() && min <= max?).then_some(max?)
    }
}

fn list_len(item: &Ty, len: &Len) -> Option<u64> {
    if item.alts.is_empty() {
        return len.contains(0).then_some(TAG + COUNT);
    }
    let item_size = max_len(item)?;
    let count = max_bound(len)?;
    Some(
        TAG.saturating_add(COUNT)
            .saturating_add(count.saturating_mul(item_size)),
    )
}

fn dict_len(key: &Ty, value: &Ty, len: &Len) -> Option<u64> {
    if key.alts.is_empty() || value.alts.is_empty() {
        return len.contains(0).then_some(TAG + COUNT);
    }
    let value_size = max_len(value)?;
    let counts = key_length_counts(key)?;
    let available = counts
        .values()
        .fold(0_u64, |total, count| total.saturating_add(*count));
    let requested = max_bound(len)?;
    let count = requested.min(available);
    if count == 0 {
        return (len.contains(0) && key_nonempty(key)).then_some(TAG + COUNT);
    }
    let key_bytes = largest_keys(&counts, count)?;
    Some(
        TAG.saturating_add(COUNT)
            .saturating_add(key_bytes)
            .saturating_add(count.saturating_mul(value_size)),
    )
}

fn key_nonempty(key: &Ty) -> bool {
    key.alts.iter().any(|alt| match alt {
        Alt::Str { text, len } => language::<PatternLang>(text, len)
            .ok()
            .and_then(|lang| lang.is_empty().ok())
            .is_some_and(|empty| !empty),
        _ => false,
    })
}

fn key_length_counts(key: &Ty) -> Option<BTreeMap<u64, u64>> {
    let mut result = BTreeMap::<u64, u64>::new();
    for alt in &key.alts {
        let Alt::Str { text, len } = alt else {
            return None;
        };
        let counts = language::<PatternLang>(text, len)
            .ok()?
            .byte_length_counts()
            .ok()??;
        for (length, count) in counts {
            let entry = result.entry(length).or_insert(0);
            // Alternatives can overlap, so summing their counts is only a safe
            // upper bound. Use a single-language histogram when exactness matters.
            *entry = entry.saturating_add(count);
        }
    }
    Some(result)
}

fn largest_keys(counts: &BTreeMap<u64, u64>, count: u64) -> Option<u64> {
    let mut remaining = count;
    let mut total = 0_u64;
    for (length, available) in counts.iter().rev() {
        if remaining == 0 {
            break;
        }
        let take = remaining.min(*available);
        total = total.saturating_add(take.saturating_mul(string_bytes(*length)));
        remaining = remaining.saturating_sub(take);
    }
    (remaining == 0).then_some(total)
}

fn string_bytes(length: u64) -> u64 {
    COUNT.saturating_add(length)
}

fn record_len(record: &Record) -> Option<u64> {
    if record.open {
        return None;
    }
    let mut required = Vec::new();
    let mut optional = Vec::new();
    for field in record.fields.values() {
        if field.ty.alts.is_empty() {
            if field.presence != Presence::Optional {
                return None;
            }
            continue;
        }
        let entry = string_bytes(field.wire.len() as u64).saturating_add(max_len(&field.ty)?);
        if field.presence == Presence::Optional {
            optional.push(entry);
        } else {
            required.push(entry);
        }
    }
    optional.sort_unstable_by(|a, b| b.cmp(a));
    let minimum = u64::try_from(required.len()).ok()?;
    let maximum = minimum.saturating_add(u64::try_from(optional.len()).ok()?);
    let requested = max_bound(&record.len)?;
    let count = requested.min(maximum);
    if count < minimum
        || !record
            .len
            .ranges
            .iter()
            .any(|range| count >= range.lo && range.hi.is_none_or(|hi| count <= hi))
    {
        return None;
    }
    let optional_count = usize::try_from(count.saturating_sub(minimum)).ok()?;
    let fields = required
        .into_iter()
        .chain(optional.into_iter().take(optional_count))
        .fold(0_u64, |total, size| total.saturating_add(size));
    Some(TAG.saturating_add(COUNT).saturating_add(fields))
}

fn sequence_len(items: &[Ty], size: impl Fn(&Ty) -> Option<u64>) -> Option<u64> {
    let mut total = TAG.saturating_add(COUNT);
    for item in items {
        total = total.saturating_add(size(item)?);
    }
    Some(total)
}

fn max_bound(len: &Len) -> Option<u64> {
    len.ranges
        .iter()
        .try_fold(0_u64, |largest, range| range.hi.map(|hi| largest.max(hi)))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::ast::Presence;
    use crate::ty::{Field, LenRange, RecordRest};

    fn text(value: &str) -> Ty {
        Ty::one(Alt::Str {
            text: Text::Literal(value.to_owned()),
            len: Len::exact(value.len() as u64),
        })
    }

    fn bounded_string(max: u64) -> Ty {
        Ty::one(Alt::Str {
            text: Text::Any,
            len: Len {
                ranges: vec![LenRange {
                    lo: 0,
                    hi: Some(max),
                }],
                len_written: true,
            },
        })
    }

    #[test]
    fn appendix_f_list_example_is_fourteen_bytes() {
        let list = Ty::one(Alt::List {
            item: Box::new(Ty::int(1, 1)),
            len: Len::exact(1),
        });
        assert_eq!(list.max_encoded_len(), Some(14));
    }

    #[test]
    fn scalar_and_union_sizes_use_the_largest_alternative() {
        assert_eq!(Ty::one(Alt::Null).max_encoded_len(), Some(1));
        assert_eq!(Ty::int(0, 10).max_encoded_len(), Some(9));
        assert_eq!(text("é").max_encoded_len(), Some(7));
        assert_eq!(Ty::bottom().max_encoded_len(), Some(0));
        let union = Ty {
            alts: vec![
                Ty::one(Alt::Null).alts[0].clone(),
                Ty::int(0, 1).alts[0].clone(),
            ],
            default: None,
        };
        assert_eq!(union.max_encoded_len(), Some(9));
    }

    #[test]
    fn unbounded_open_and_pending_types_have_no_maximum() {
        assert_eq!(Ty::string().max_encoded_len(), None);
        assert_eq!(Ty::top().max_encoded_len(), None);
        assert_eq!(Ty::one(Alt::Pending(vec![])).max_encoded_len(), None);
        let open = Ty::one(Alt::Record(Record {
            fields: BTreeMap::new(),
            open: true,
            len: Len::any(),
            len_written: false,
            rest: None,
        }));
        assert_eq!(open.max_encoded_len(), None);
    }

    #[test]
    fn option_result_and_variant_include_their_tags_and_names() {
        let option = Ty::one(Alt::Option(Box::new(Ty::one(Alt::Null))));
        assert_eq!(option.max_encoded_len(), Some(2));
        let result = Ty::one(Alt::Result(
            Box::new(Ty::one(Alt::Null)),
            Box::new(Ty::int(0, 1)),
        ));
        assert_eq!(result.max_encoded_len(), Some(10));
        let variant = Ty::one(Alt::Variant(vec![("ok".to_owned(), Ty::one(Alt::Null))]));
        assert_eq!(variant.max_encoded_len(), Some(8));
    }

    #[test]
    fn bottom_items_allow_only_empty_collections() {
        let list = Ty::one(Alt::List {
            item: Box::new(Ty::bottom()),
            len: Len::any(),
        });
        assert_eq!(list.max_encoded_len(), Some(5));
        let list = Ty::one(Alt::List {
            item: Box::new(Ty::bottom()),
            len: Len::exact(1),
        });
        assert_eq!(list.max_encoded_len(), None);
        let dict = Ty::one(Alt::Dict {
            key: Box::new(Ty::string()),
            value: Box::new(Ty::bottom()),
            len: Len::any(),
        });
        assert_eq!(dict.max_encoded_len(), Some(5));
    }

    #[test]
    fn dictionary_accounts_for_distinct_keys_and_utf8_costs() {
        let key = Ty::one(Alt::Str {
            text: Text::Constrained {
                matches: vec!["[ab]".to_owned()],
                excludes: vec![],
                order: vec![],
                not_literals: vec![],
            },
            len: Len::exact(1),
        });
        let dict = Ty::one(Alt::Dict {
            key: Box::new(key),
            value: Box::new(Ty::one(Alt::Null)),
            len: Len::any(),
        });
        assert_eq!(dict.max_encoded_len(), Some(18));
    }

    #[test]
    fn closed_record_uses_wire_names_and_optional_maxima() {
        let record = Ty::one(Alt::Record(Record {
            fields: BTreeMap::from([
                (
                    "a".to_owned(),
                    Field {
                        presence: Presence::Plain,
                        wire: "long".to_owned(),
                        ty: Ty::one(Alt::Null),
                    },
                ),
                (
                    "b".to_owned(),
                    Field {
                        presence: Presence::Optional,
                        wire: "b".to_owned(),
                        ty: text("é"),
                    },
                ),
            ]),
            open: false,
            len: Len::any(),
            len_written: false,
            rest: None,
        }));
        assert_eq!(record.max_encoded_len(), Some(22));
    }

    #[test]
    fn arithmetic_saturates_instead_of_wrapping() {
        let list = Ty::one(Alt::List {
            item: Box::new(Ty::one(Alt::Bytes {
                len: Len::exact(u64::MAX),
            })),
            len: Len::exact(u64::MAX),
        });
        assert_eq!(list.max_encoded_len(), Some(u64::MAX));
    }
}
