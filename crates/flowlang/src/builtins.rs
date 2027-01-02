//! The closed built-in catalog and runtime dispatcher.

mod collections;
mod numbers;
pub(crate) mod typing;
// mod text;
// mod encoding;
// mod time;

use crate::ty::Ty;
use crate::value::Value;
use crate::value::scalar::EvalError;

/// A parameter in a built-in signature. `#` denotes an explicit type argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Param {
    Any,
    Number,
    Int,
    Float,
    Bool,
    String,
    Bytes,
    Instant,
    List,
    Dict,
    Record,
    Option,
    Result,
    Tuple,
    Variadic,
    Type,
    Literal,
}

/// The result shape used by the checker. `Same` preserves a shared operand type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultType {
    Any,
    Same,
    Int,
    Float,
    Number,
    Bool,
    String,
    Bytes,
    Instant,
    List,
    Dict,
    Record,
    Tuple,
    Option,
    Result,
    Variant,
    Context,
}

/// A proof obligation that the checker must discharge before evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProofDuty {
    None,
    Fits,
    Membership,
    NonzeroDivisor,
    DivisionFits,
    ExactDivision,
    OrderedBounds,
    ValidIndex,
    PowerRange,
    PowerRangeAndFits,
    Nonnegative,
    DecimalPlaces,
    FixedDecimalPlaces,
    DecimalPlacesAndFinite,
    Radix,
    Finite,
    Step,
    PartitionSize,
    PartialSumsFinite,
    PartialSumsFitAndFinite,
    NonemptyText,
    NonemptyTextAndNonnegativeCount,
    NonnegativeCount,
    PositiveWidth,
    InstantRange,
}

/// Cost surcharge beyond the common `1 + L` charge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surcharge {
    None,
    Constant(u64),
    ValueEncoding,
    Items,
    ItemEncodingPairs,
    Unique,
    Sort,
    PerItem,
    DictLookup,
    TextProduct,
    TextSquare,
    TextLength,
    Padding,
    HashBytes,
    JsonType,
    Time,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signature {
    pub name: &'static str,
    pub params: &'static [Param],
    pub result: ResultType,
    pub proof: ProofDuty,
    pub surcharge: Surcharge,
}

const fn sig(
    name: &'static str,
    params: &'static [Param],
    result: ResultType,
    proof: ProofDuty,
    surcharge: Surcharge,
) -> Signature {
    Signature {
        name,
        params,
        result,
        proof,
        surcharge,
    }
}

use Param::{
    Any as A, Bytes as Y, Dict as D, Float as F, Instant as I, Int as N, List as L, Literal as Q,
    Number as M, Option as O, Record as R, Result as X, String as S, Type as T, Variadic as V,
};
use ProofDuty as P;
use ResultType as RT;
use Surcharge as C;

/// Every function in the closed catalog at spec lines 915-1057.
pub const SIGNATURES: &[Signature] = &[
    sig("check", &[A, T], RT::Context, P::Membership, C::None),
    sig("as", &[A, T], RT::Option, P::None, C::ValueEncoding),
    sig("kind", &[A], RT::String, P::None, C::None),
    sig("format", &[Q, V], RT::String, P::None, C::None),
    sig("some", &[A], RT::Option, P::None, C::None),
    sig("none", &[], RT::Option, P::None, C::None),
    sig("is_some", &[O], RT::Bool, P::None, C::None),
    sig("or_default", &[O, A], RT::Same, P::None, C::None),
    sig("ok", &[A], RT::Result, P::None, C::None),
    sig("error", &[A], RT::Result, P::None, C::None),
    sig("is_ok", &[X], RT::Bool, P::None, C::None),
    sig("tuple", &[V], RT::Tuple, P::None, C::None),
    sig("variant", &[Q, A], RT::Variant, P::None, C::None),
    sig("abs", &[M], RT::Same, P::Fits, C::None),
    sig("min", &[M, M], RT::Same, P::None, C::None),
    sig("max", &[M, M], RT::Same, P::None, C::None),
    sig("clamp", &[M, M, M], RT::Same, P::OrderedBounds, C::None),
    sig("div_exact", &[N, N], RT::Int, P::ExactDivision, C::None),
    sig("div_floor", &[N, N], RT::Int, P::DivisionFits, C::None),
    sig("div_ceil", &[N, N], RT::Int, P::DivisionFits, C::None),
    sig(
        "pow",
        &[N, N],
        RT::Int,
        P::PowerRangeAndFits,
        C::Constant(64),
    ),
    sig("sqrt", &[F], RT::Float, P::Nonnegative, C::Constant(64)),
    sig("to_float", &[N], RT::Float, P::None, C::None),
    sig("floor", &[F], RT::Int, P::Fits, C::None),
    sig("ceil", &[F], RT::Int, P::Fits, C::None),
    sig("round", &[F], RT::Int, P::Fits, C::None),
    sig(
        "round_to",
        &[F, N],
        RT::Float,
        P::DecimalPlacesAndFinite,
        C::Constant(64),
    ),
    sig("decimal", &[N], RT::String, P::None, C::None),
    sig("radix", &[N, N], RT::String, P::Radix, C::Constant(64)),
    sig(
        "fixed",
        &[F, N],
        RT::String,
        P::FixedDecimalPlaces,
        C::Constant(330),
    ),
    sig("float_text", &[F], RT::String, P::None, C::Constant(64)),
    sig("parse_int", &[S], RT::Option, P::None, C::None),
    sig("parse_float", &[S], RT::Option, P::None, C::None),
    sig("mix", &[N, N], RT::Int, P::None, C::Constant(64)),
    sig("bare", &[M], RT::Same, P::None, C::None),
    sig("len", &[A], RT::Int, P::None, C::None),
    sig("get", &[L, N], RT::Option, P::None, C::None),
    sig("get", &[D, S], RT::Option, P::None, C::DictLookup),
    sig("first", &[L], RT::Option, P::None, C::None),
    sig("last", &[L], RT::Option, P::None, C::None),
    sig("only", &[L], RT::Option, P::None, C::None),
    sig("append", &[L, A], RT::List, P::None, C::None),
    sig("extend", &[L, L], RT::List, P::None, C::None),
    sig("set_at", &[L, N, A], RT::List, P::ValidIndex, C::None),
    sig("slice", &[L, N, N], RT::List, P::None, C::None),
    sig("contains", &[L, A], RT::Bool, P::None, C::ItemEncodingPairs),
    sig(
        "index_of",
        &[L, A],
        RT::Option,
        P::None,
        C::ItemEncodingPairs,
    ),
    sig("reverse", &[L], RT::List, P::None, C::Items),
    sig("flatten", &[L], RT::List, P::None, C::Items),
    sig("unique", &[L], RT::List, P::None, C::Unique),
    sig("sort", &[L], RT::List, P::None, C::Sort),
    sig("zip", &[L, L], RT::List, P::None, C::Items),
    sig("enumerate", &[L], RT::List, P::None, C::Items),
    sig("range", &[N, N, N], RT::List, P::Step, C::PerItem),
    sig("partition", &[L, N], RT::List, P::PartitionSize, C::Items),
    sig("sum", &[L], RT::Same, P::PartialSumsFitAndFinite, C::Items),
    sig("average", &[L], RT::Option, P::PartialSumsFinite, C::Items),
    sig("min_of", &[L], RT::Option, P::None, C::Items),
    sig("max_of", &[L], RT::Option, P::None, C::Items),
    sig("has", &[D, S], RT::Bool, P::None, C::DictLookup),
    sig("keys", &[D], RT::List, P::None, C::Items),
    sig("values", &[D], RT::List, P::None, C::Items),
    sig("entries", &[D], RT::List, P::None, C::Items),
    sig("from_entries", &[L], RT::Dict, P::None, C::Sort),
    sig("put", &[D, A, A], RT::Dict, P::None, C::Items),
    sig("without", &[D, S], RT::Dict, P::None, C::Items),
    sig("merge", &[A, A], RT::Same, P::None, C::Items),
    sig("to_dict", &[R], RT::Dict, P::None, C::Items),
    sig("concat", &[S, V], RT::String, P::None, C::None),
    sig("join", &[L, S], RT::String, P::None, C::None),
    sig("text_len", &[S], RT::Int, P::None, C::None),
    sig("substring", &[S, N, N], RT::String, P::None, C::None),
    sig("upper", &[S], RT::String, P::None, C::None),
    sig("lower", &[S], RT::String, P::None, C::None),
    sig("trim", &[S], RT::String, P::None, C::None),
    sig("squeeze", &[S], RT::String, P::None, C::None),
    sig(
        "pad_left",
        &[S, N, Q],
        RT::String,
        P::PositiveWidth,
        C::Padding,
    ),
    sig(
        "pad_right",
        &[S, N, Q],
        RT::String,
        P::PositiveWidth,
        C::Padding,
    ),
    sig("starts_with", &[S, S], RT::Bool, P::None, C::None),
    sig("ends_with", &[S, S], RT::Bool, P::None, C::None),
    sig("includes", &[S, S], RT::Bool, P::None, C::TextProduct),
    sig("before", &[S, S], RT::String, P::None, C::TextProduct),
    sig("after", &[S, S], RT::String, P::None, C::TextProduct),
    sig(
        "replace",
        &[S, Q, S, N],
        RT::String,
        P::NonemptyTextAndNonnegativeCount,
        C::TextProduct,
    ),
    sig("split", &[S, Q], RT::List, P::NonemptyText, C::TextProduct),
    sig(
        "split_text",
        &[S, Q],
        RT::List,
        P::NonemptyText,
        C::TextProduct,
    ),
    sig("glob", &[S, Q], RT::Bool, P::None, C::TextProduct),
    sig("matches", &[S, Q], RT::Bool, P::None, C::TextLength),
    sig(
        "find_all",
        &[S, Q, N],
        RT::List,
        P::NonnegativeCount,
        C::TextSquare,
    ),
    sig(
        "replace_matches",
        &[S, Q, S, N],
        RT::String,
        P::NonnegativeCount,
        C::TextSquare,
    ),
    sig("split_matches", &[S, Q], RT::List, P::None, C::TextSquare),
    sig("utf8", &[S], RT::Bytes, P::None, C::None),
    sig("text", &[Y], RT::Result, P::None, C::None),
    sig("bytes_len", &[A], RT::Int, P::None, C::None),
    sig("encode64", &[Y], RT::String, P::None, C::None),
    sig("decode64", &[S], RT::Result, P::None, C::None),
    sig("hex", &[Y], RT::String, P::None, C::None),
    sig("unhex", &[S], RT::Result, P::None, C::None),
    sig("uri_component", &[S], RT::String, P::None, C::None),
    sig("uri_text", &[S], RT::String, P::None, C::None),
    sig("uri_decode", &[S], RT::Result, P::None, C::None),
    sig("hash", &[Q, Y], RT::String, P::None, C::HashBytes),
    sig("to_json", &[A], RT::String, P::None, C::None),
    sig("parse_json", &[S, T], RT::Result, P::None, C::JsonType),
    sig("parse_instant", &[S], RT::Option, P::None, C::Time),
    sig("instant_text", &[I], RT::String, P::None, C::Time),
    sig("epoch_seconds", &[I], RT::Int, P::None, C::Time),
    sig("from_epoch", &[N], RT::Instant, P::InstantRange, C::Time),
    sig(
        "add_seconds",
        &[I, N],
        RT::Instant,
        P::InstantRange,
        C::Time,
    ),
    sig("seconds_between", &[I, I], RT::Int, P::None, C::Time),
    sig("date_parts", &[I], RT::Record, P::None, C::Time),
    sig("from_parts", &[R], RT::Option, P::None, C::Time),
];

pub fn signature(name: &str) -> Option<&'static Signature> {
    SIGNATURES.iter().find(|signature| signature.name == name)
}

/// Dispatch a call. A known name with bad operands is E_TYPE, never E_UNKNOWN.
pub fn call(name: &str, args: &[Value], types: &[Ty]) -> Result<Value, EvalError> {
    if signature(name).is_none() {
        return Err(EvalError::unknown());
    }
    if let Some(result) = collections::call(name, args, types) {
        return result;
    }
    if let Some(result) = numbers::call(name, args, types) {
        return result;
    }
    //     .or_else(|| text::call(name, args, types))
    //     .or_else(|| encoding::call(name, args, types))
    //     .or_else(|| time::call(name, args, types))
    Err(EvalError::ty())
}

#[cfg(test)]
mod tests {
    use super::{SIGNATURES, call, signature};
    use crate::value::Value;
    use std::collections::BTreeSet;

    #[test]
    fn catalog_is_complete_and_unique_except_overloads() {
        const EXPECTED: &[&str] = &[
            "check",
            "as",
            "kind",
            "format",
            "some",
            "none",
            "is_some",
            "or_default",
            "ok",
            "error",
            "is_ok",
            "tuple",
            "variant",
            "abs",
            "min",
            "max",
            "clamp",
            "div_exact",
            "div_floor",
            "div_ceil",
            "pow",
            "sqrt",
            "to_float",
            "floor",
            "ceil",
            "round",
            "round_to",
            "decimal",
            "radix",
            "fixed",
            "float_text",
            "parse_int",
            "parse_float",
            "mix",
            "bare",
            "len",
            "get",
            "first",
            "last",
            "only",
            "append",
            "extend",
            "set_at",
            "slice",
            "contains",
            "index_of",
            "reverse",
            "flatten",
            "unique",
            "sort",
            "zip",
            "enumerate",
            "range",
            "partition",
            "sum",
            "average",
            "min_of",
            "max_of",
            "has",
            "keys",
            "values",
            "entries",
            "from_entries",
            "put",
            "without",
            "merge",
            "to_dict",
            "concat",
            "join",
            "text_len",
            "substring",
            "upper",
            "lower",
            "trim",
            "squeeze",
            "pad_left",
            "pad_right",
            "starts_with",
            "ends_with",
            "includes",
            "before",
            "after",
            "replace",
            "split",
            "split_text",
            "glob",
            "matches",
            "find_all",
            "replace_matches",
            "split_matches",
            "utf8",
            "text",
            "bytes_len",
            "encode64",
            "decode64",
            "hex",
            "unhex",
            "uri_component",
            "uri_text",
            "uri_decode",
            "hash",
            "to_json",
            "parse_json",
            "parse_instant",
            "instant_text",
            "epoch_seconds",
            "from_epoch",
            "add_seconds",
            "seconds_between",
            "date_parts",
            "from_parts",
        ];
        let names: BTreeSet<&str> = SIGNATURES.iter().map(|entry| entry.name).collect();
        let expected: BTreeSet<&str> = EXPECTED.iter().copied().collect();
        assert_eq!(names, expected);
        assert_eq!(names.len(), 111);
        assert_eq!(SIGNATURES.len(), 112);
        let mut counts = std::collections::BTreeMap::new();
        for entry in SIGNATURES {
            *counts.entry(entry.name).or_insert(0_usize) += 1;
        }
        assert_eq!(counts.get("get"), Some(&2));
        assert!(
            counts
                .iter()
                .all(|(name, count)| *name == "get" || *count == 1)
        );
        for entry in SIGNATURES {
            assert!(signature(entry.name).is_some(), "{}", entry.name);
        }
    }

    #[test]
    fn unknown_is_distinct_from_a_known_unimplemented_call() {
        assert_eq!(
            call("not_in_the_closed_catalog", &[], &[])
                .err()
                .map(|e| e.code),
            Some("E_UNKNOWN")
        );
        assert_eq!(
            call("abs", &[Value::Bool(true)], &[]).err().map(|e| e.code),
            Some("E_TYPE")
        );
        assert_eq!(
            call(
                "matches",
                &[Value::Str("a".to_owned()), Value::Str("a".to_owned())],
                &[]
            )
            .err()
            .map(|e| e.code),
            Some("E_TYPE")
        );
    }

    #[test]
    fn proof_duties_match_the_spec_column() {
        use super::ProofDuty as P;
        let expected = [
            ("check", P::Membership),
            ("abs", P::Fits),
            ("clamp", P::OrderedBounds),
            ("div_exact", P::ExactDivision),
            ("div_floor", P::DivisionFits),
            ("div_ceil", P::DivisionFits),
            ("pow", P::PowerRangeAndFits),
            ("sqrt", P::Nonnegative),
            ("floor", P::Fits),
            ("ceil", P::Fits),
            ("round", P::Fits),
            ("round_to", P::DecimalPlacesAndFinite),
            ("radix", P::Radix),
            ("fixed", P::FixedDecimalPlaces),
            ("set_at", P::ValidIndex),
            ("range", P::Step),
            ("partition", P::PartitionSize),
            ("sum", P::PartialSumsFitAndFinite),
            ("average", P::PartialSumsFinite),
            ("pad_left", P::PositiveWidth),
            ("pad_right", P::PositiveWidth),
            ("replace", P::NonemptyTextAndNonnegativeCount),
            ("split", P::NonemptyText),
            ("split_text", P::NonemptyText),
            ("find_all", P::NonnegativeCount),
            ("replace_matches", P::NonnegativeCount),
            ("from_epoch", P::InstantRange),
            ("add_seconds", P::InstantRange),
        ];
        for entry in SIGNATURES {
            let wanted = expected
                .iter()
                .find(|(name, _)| *name == entry.name)
                .map_or(P::None, |(_, duty)| *duty);
            assert_eq!(entry.proof, wanted, "{}", entry.name);
        }
        assert_eq!(expected.len(), 28);
    }
}
