//! General, list, dictionary and record built-ins.
use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::ty::Ty;
use crate::value::Value;
use crate::value::scalar::{EvalError, EvalResult, Order, compare, equal, finite};

const MAX_TUPLE: usize = 64;
const MAX_RANGE_ITEMS: u128 = 1_000_000;

pub(crate) fn call(name: &str, args: &[Value], types: &[Ty]) -> Option<Result<Value, EvalError>> {
    let result = match (name, args) {
        ("check", [value]) => types.first().map_or(Err(EvalError::ty()), |ty| {
            belongs(ty, value).and_then(|yes| {
                if yes {
                    Ok(value.clone())
                } else {
                    Err(EvalError::ty())
                }
            })
        }),
        ("as", [value]) => types.first().map_or(Err(EvalError::ty()), |ty| {
            belongs(ty, value).map(|yes| {
                if yes {
                    Value::Some(Box::new(value.clone()))
                } else {
                    Value::None
                }
            })
        }),
        ("kind", [value]) => Ok(Value::Str(kind(value).to_owned())),
        ("format", [Value::Str(template), rest @ ..]) => format(template, rest),
        ("some", [value]) => Ok(Value::Some(Box::new(value.clone()))),
        ("none", []) => Ok(Value::None),
        ("is_some", [Value::Some(_)]) => Ok(Value::Bool(true)),
        ("is_some", [Value::None]) => Ok(Value::Bool(false)),
        ("or_default", [Value::Some(value), _]) => Ok((**value).clone()),
        ("or_default", [Value::None, default]) => Ok(default.clone()),
        ("ok", [value]) => Ok(Value::Ok(Box::new(value.clone()))),
        ("error", [value]) => Ok(Value::Error(Box::new(value.clone()))),
        ("is_ok", [Value::Ok(_)]) => Ok(Value::Bool(true)),
        ("is_ok", [Value::Error(_)]) => Ok(Value::Bool(false)),
        ("tuple", values) if values.is_empty() || values.len() > MAX_TUPLE => {
            Err(EvalError::range())
        }
        ("tuple", values) => Ok(Value::Tuple(values.to_vec())),
        ("variant", [Value::Str(name), value]) => {
            Ok(Value::Variant(name.clone(), Box::new(value.clone())))
        }
        ("len", [Value::List(values)]) => length(values.len()),
        ("len", [Value::Dict(entries)]) => length(entries.len()),
        ("get", [Value::List(values), Value::Int(index)]) => Ok(at(values, *index)),
        ("get", [Value::Dict(entries), Value::Str(key)]) => Ok(optional(entries.get(key))),
        ("first", [Value::List(values)]) => Ok(optional(values.first())),
        ("last", [Value::List(values)]) => Ok(optional(values.last())),
        ("only", [Value::List(values)]) => match values.as_slice() {
            [value] => Ok(Value::Some(Box::new(value.clone()))),
            _ => Ok(Value::None),
        },
        ("append", [Value::List(values), value]) => append(values, value),
        ("extend", [Value::List(left), Value::List(right)]) => extend(left, right),
        ("set_at", [Value::List(values), Value::Int(index), value]) => {
            set_at(values, *index, value)
        }
        ("slice", [Value::List(values), Value::Int(lo), Value::Int(hi)]) => slice(values, *lo, *hi),
        ("contains", [Value::List(values), value]) => {
            Ok(Value::Bool(values.iter().any(|item| equal(item, value))))
        }
        ("index_of", [Value::List(values), value]) => index_of(values, value),
        ("reverse", [Value::List(values)]) => {
            let mut result = values.clone();
            result.reverse();
            Ok(Value::List(result))
        }
        ("flatten", [Value::List(values)]) => flatten(values),
        ("unique", [Value::List(values)]) => unique(values),
        ("sort", [Value::List(values)]) => sort(values),
        ("zip", [Value::List(left), Value::List(right)]) => zip(left, right),
        ("enumerate", [Value::List(values)]) => enumerate(values),
        ("range", [Value::Int(lo), Value::Int(hi), Value::Int(step)]) => range(*lo, *hi, *step),
        ("partition", [Value::List(values), Value::Int(size)]) => partition(values, *size),
        ("sum", [Value::List(values)]) => sum(values),
        ("average", [Value::List(values)]) => average(values),
        ("min_of", [Value::List(values)]) => extremum(values, false),
        ("max_of", [Value::List(values)]) => extremum(values, true),
        ("has", [Value::Dict(entries), Value::Str(key)]) => {
            Ok(Value::Bool(entries.contains_key(key)))
        }
        ("keys", [Value::Dict(entries)]) => Ok(Value::List(
            entries.keys().map(|key| Value::Str(key.clone())).collect(),
        )),
        ("values", [Value::Dict(entries)]) => Ok(Value::List(entries.values().cloned().collect())),
        ("entries", [Value::Dict(entries)]) => Ok(Value::List(
            entries
                .iter()
                .map(|(key, value)| entry(key, value))
                .collect(),
        )),
        ("from_entries", [Value::List(values)]) => from_entries(values),
        ("put", [Value::Dict(entries), Value::Str(key), value]) => {
            let mut result = entries.clone();
            result.insert(key.clone(), value.clone());
            Ok(Value::Dict(result))
        }
        ("without", [Value::Dict(entries), Value::Str(key)]) => {
            let mut result = entries.clone();
            result.remove(key);
            Ok(Value::Dict(result))
        }
        ("merge", [Value::Dict(left), Value::Dict(right)]) => {
            let mut result = left.clone();
            result.extend(right.clone());
            Ok(Value::Dict(result))
        }
        ("merge", [Value::Record(left), Value::Record(right)]) => {
            let mut result = left.clone();
            result.extend(right.clone());
            Ok(Value::Record(result))
        }
        ("to_dict", [Value::Record(fields)]) => Ok(Value::Dict(fields.clone())),
        (
            "check" | "as" | "kind" | "format" | "some" | "none" | "is_some" | "ok" | "error"
            | "is_ok" | "or_default" | "variant" | "len" | "get" | "first" | "last" | "only"
            | "append" | "extend" | "set_at" | "slice" | "contains" | "index_of" | "reverse"
            | "flatten" | "unique" | "sort" | "zip" | "enumerate" | "range" | "partition" | "sum"
            | "average" | "min_of" | "max_of" | "has" | "keys" | "values" | "entries"
            | "from_entries" | "put" | "without" | "merge" | "to_dict",
            _,
        ) => Err(EvalError::ty()),
        _ => return None,
    };
    Some(result)
}

fn belongs(ty: &Ty, value: &Value) -> EvalResult<bool> {
    ty.try_contains(value)
        .map_err(|_| EvalError::new("E_UNPROVED", "type membership is not provable"))
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Unit => "unit",
        Value::Bool(_) => "bool",
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::Instant(_) => "instant",
        Value::Str(_) => "string",
        Value::Bytes(_) => "bytes",
        Value::List(_) => "list",
        Value::Tuple(_) => "tuple",
        Value::Record(_) => "record",
        Value::Dict(_) => "dict",
        Value::None | Value::Some(_) => "option",
        Value::Ok(_) | Value::Error(_) => "result",
        Value::Variant(_, _) => "variant",
    }
}

fn format(template: &str, args: &[Value]) -> EvalResult<Value> {
    let mut output = String::new();
    let mut chars = template.chars().peekable();
    let mut operands = args.iter();
    while let Some(ch) = chars.next() {
        match ch {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                output.push('{');
            }
            '{' => {
                if chars.next() != Some('}') {
                    return Err(EvalError::ty());
                }
                let value = operands.next().ok_or_else(EvalError::ty)?;
                match value {
                    Value::Str(text) => output.push_str(text),
                    Value::Int(number) => output.push_str(&number.to_string()),
                    Value::Bool(boolean) => {
                        output.push_str(if *boolean { "true" } else { "false" })
                    }
                    _ => return Err(EvalError::ty()),
                }
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                output.push('}');
            }
            '}' => return Err(EvalError::ty()),
            _ => output.push(ch),
        }
    }
    if operands.next().is_some() {
        return Err(EvalError::ty());
    }
    Ok(Value::Str(output))
}

fn length(len: usize) -> EvalResult<Value> {
    i64::try_from(len)
        .map(Value::Int)
        .map_err(|_| EvalError::overflow())
}

fn optional(value: Option<&Value>) -> Value {
    value.map_or(Value::None, |value| Value::Some(Box::new(value.clone())))
}

fn at(values: &[Value], index: i64) -> Value {
    usize::try_from(index)
        .ok()
        .and_then(|index| values.get(index))
        .map_or(Value::None, |value| Value::Some(Box::new(value.clone())))
}

fn append(values: &[Value], value: &Value) -> EvalResult<Value> {
    let mut result = Vec::with_capacity(
        values
            .len()
            .checked_add(1)
            .ok_or_else(EvalError::overflow)?,
    );
    result.extend_from_slice(values);
    result.push(value.clone());
    Ok(Value::List(result))
}

fn extend(left: &[Value], right: &[Value]) -> EvalResult<Value> {
    let capacity = left
        .len()
        .checked_add(right.len())
        .ok_or_else(EvalError::overflow)?;
    let mut result = Vec::with_capacity(capacity);
    result.extend_from_slice(left);
    result.extend_from_slice(right);
    Ok(Value::List(result))
}

fn set_at(values: &[Value], index: i64, value: &Value) -> EvalResult<Value> {
    let index = usize::try_from(index).map_err(|_| EvalError::index())?;
    if index >= values.len() {
        return Err(EvalError::index());
    }
    let mut result = values.to_vec();
    if let Some(slot) = result.get_mut(index) {
        *slot = value.clone();
    }
    Ok(Value::List(result))
}

fn slice(values: &[Value], lo: i64, hi: i64) -> EvalResult<Value> {
    let len = i64::try_from(values.len()).map_err(|_| EvalError::overflow())?;
    let lo = lo.clamp(0, len);
    let hi = hi.clamp(0, len);
    if hi <= lo {
        return Ok(Value::List(Vec::new()));
    }
    let capacity = usize::try_from(hi)
        .ok()
        .and_then(|end| end.checked_sub(usize::try_from(lo).ok()?))
        .ok_or_else(EvalError::overflow)?;
    let start = usize::try_from(lo).map_err(|_| EvalError::range())?;
    let end = usize::try_from(hi).map_err(|_| EvalError::range())?;
    values
        .get(start..end)
        .map(|part| {
            let mut result = Vec::with_capacity(capacity);
            result.extend_from_slice(part);
            Value::List(result)
        })
        .ok_or_else(EvalError::index)
}

fn index_of(values: &[Value], sought: &Value) -> EvalResult<Value> {
    for (index, value) in values.iter().enumerate() {
        if equal(value, sought) {
            return i64::try_from(index)
                .map(|index| Value::Some(Box::new(Value::Int(index))))
                .map_err(|_| EvalError::overflow());
        }
    }
    Ok(Value::None)
}

fn flatten(values: &[Value]) -> EvalResult<Value> {
    let mut result = Vec::new();
    for value in values {
        let Value::List(inner) = value else {
            return Err(EvalError::ty());
        };
        let capacity = result
            .len()
            .checked_add(inner.len())
            .ok_or_else(EvalError::overflow)?;
        result.reserve(capacity.saturating_sub(result.len()));
        result.extend(inner.iter().cloned());
    }
    Ok(Value::List(result))
}

fn unique(values: &[Value]) -> EvalResult<Value> {
    let mut result: Vec<Value> = Vec::new();
    for value in values {
        if !result.iter().any(|present| equal(present, value)) {
            result.push(value.clone());
        }
    }
    Ok(Value::List(result))
}

fn sort(values: &[Value]) -> EvalResult<Value> {
    let mut decorated: Vec<(usize, Value)> = values.iter().cloned().enumerate().collect();
    let mut failure = None;
    decorated.sort_by(|(ai, a), (bi, b)| {
        if failure.is_some() {
            return Ordering::Equal;
        }
        match compare(a, b) {
            Ok(Order::Less) => Ordering::Less,
            Ok(Order::Greater) => Ordering::Greater,
            Ok(Order::Equal) => ai.cmp(bi),
            Err(error) => {
                failure = Some(error);
                Ordering::Equal
            }
        }
    });
    if let Some(error) = failure {
        return Err(error);
    }
    Ok(Value::List(
        decorated.into_iter().map(|(_, value)| value).collect(),
    ))
}

fn zip(left: &[Value], right: &[Value]) -> EvalResult<Value> {
    Ok(Value::List(
        left.iter()
            .zip(right)
            .map(|(a, b)| Value::Tuple(vec![a.clone(), b.clone()]))
            .collect(),
    ))
}

fn enumerate(values: &[Value]) -> EvalResult<Value> {
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let index = i64::try_from(index).map_err(|_| EvalError::overflow())?;
            let mut fields = BTreeMap::new();
            fields.insert("index".to_owned(), Value::Int(index));
            fields.insert("item".to_owned(), value.clone());
            Ok(Value::Record(fields))
        })
        .collect::<EvalResult<Vec<_>>>()
        .map(Value::List)
}

fn range(lo: i64, hi: i64, step: i64) -> EvalResult<Value> {
    if step == 0 {
        return Err(EvalError::div_zero());
    }
    let end = i128::from(hi);
    let start = i128::from(lo);
    let increment = i128::from(step);
    let count = if (step > 0 && start < end) || (step < 0 && start > end) {
        let distance = (end - start).abs();
        let stride = increment.abs();
        distance
            .checked_add(stride - 1)
            .ok_or_else(EvalError::overflow)?
            .checked_div(stride)
            .ok_or_else(EvalError::overflow)? as u128
    } else {
        0
    };
    if count > MAX_RANGE_ITEMS {
        return Err(EvalError::new("E_LIMIT", "range is too large"));
    }
    let capacity = usize::try_from(count).map_err(|_| EvalError::range())?;
    let mut result = Vec::new();
    result
        .try_reserve_exact(capacity)
        .map_err(|_| EvalError::new("E_LIMIT", "range is too large"))?;
    let mut current = start;
    while (step > 0 && current < end) || (step < 0 && current > end) {
        let value = i64::try_from(current).map_err(|_| EvalError::overflow())?;
        result.push(Value::Int(value));
        current = current
            .checked_add(increment)
            .ok_or_else(EvalError::overflow)?;
    }
    Ok(Value::List(result))
}

fn partition(values: &[Value], size: i64) -> EvalResult<Value> {
    let size = usize::try_from(size).map_err(|_| EvalError::range())?;
    if size == 0 {
        return Err(EvalError::range());
    }
    Ok(Value::List(
        values
            .chunks(size)
            .map(|part| Value::List(part.to_vec()))
            .collect(),
    ))
}

fn sum(values: &[Value]) -> EvalResult<Value> {
    if values.iter().all(|value| matches!(value, Value::Int(_))) {
        let mut total = 0_i64;
        for value in values {
            let Value::Int(number) = value else {
                return Err(EvalError::ty());
            };
            total = total.checked_add(*number).ok_or_else(EvalError::overflow)?;
        }
        return Ok(Value::Int(total));
    }
    if values.iter().all(|value| matches!(value, Value::Float(_))) {
        let mut total = 0.0_f64;
        for value in values {
            let Value::Float(number) = value else {
                return Err(EvalError::ty());
            };
            total = finite(total + number)?;
        }
        return Ok(Value::Float(total));
    }
    if values.is_empty() {
        return Ok(Value::Int(0));
    }
    Err(EvalError::ty())
}

fn average(values: &[Value]) -> EvalResult<Value> {
    if values.is_empty() {
        return Ok(Value::None);
    }
    let mut total = 0.0_f64;
    for value in values {
        let Value::Float(number) = value else {
            return Err(EvalError::ty());
        };
        total = finite(total + number)?;
    }
    let count = values
        .len()
        .to_string()
        .parse::<f64>()
        .map_err(|_| EvalError::overflow())?;
    finite(total / count).map(|value| Value::Some(Box::new(Value::Float(value))))
}

fn extremum(values: &[Value], greatest: bool) -> EvalResult<Value> {
    let Some(first) = values.first() else {
        return Ok(Value::None);
    };
    let mut best = first;
    for value in values.iter().skip(1) {
        let order = compare(value, best)?;
        if (greatest && order == Order::Greater) || (!greatest && order == Order::Less) {
            best = value;
        }
    }
    Ok(Value::Some(Box::new(best.clone())))
}

fn entry(key: &str, value: &Value) -> Value {
    let mut fields = BTreeMap::new();
    fields.insert("key".to_owned(), Value::Str(key.to_owned()));
    fields.insert("value".to_owned(), value.clone());
    Value::Record(fields)
}

fn from_entries(values: &[Value]) -> EvalResult<Value> {
    let mut result = BTreeMap::new();
    for value in values {
        let Value::Record(fields) = value else {
            return Err(EvalError::ty());
        };
        let (Some(Value::Str(key)), Some(value)) = (fields.get("key"), fields.get("value")) else {
            return Err(EvalError::ty());
        };
        result.insert(key.clone(), value.clone());
    }
    Ok(Value::Dict(result))
}

#[cfg(test)]
mod tests {
    use super::call;
    use crate::ty::Ty;
    use crate::value::Value;
    use crate::value::scalar::EvalError;

    fn ints(values: &[i64]) -> Value {
        Value::List(values.iter().copied().map(Value::Int).collect())
    }

    fn some(value: Value) -> Value {
        Value::Some(Box::new(value))
    }

    fn record(fields: &[(&str, Value)]) -> Value {
        Value::Record(
            fields
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone()))
                .collect(),
        )
    }

    fn dict(fields: &[(&str, Value)]) -> Value {
        Value::Dict(
            fields
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone()))
                .collect(),
        )
    }

    fn eval(name: &str, args: &[Value]) -> Result<Value, EvalError> {
        call(name, args, &[]).ok_or_else(EvalError::unknown)?
    }

    fn error_code(result: Result<Value, EvalError>) -> Option<&'static str> {
        result.err().map(|error| error.code)
    }

    #[test]
    fn dispatch_returns_none_only_for_other_lanes() {
        assert!(call("map", &[], &[]).is_none());
        assert_eq!(error_code(eval("len", &[])), Some("E_TYPE"));
    }

    #[test]
    fn general_constructors_and_predicates() {
        assert_eq!(eval("some", &[Value::Int(7)]), Ok(some(Value::Int(7))));
        assert_eq!(eval("none", &[]), Ok(Value::None));
        assert_eq!(eval("is_some", &[Value::None]), Ok(Value::Bool(false)));
        assert_eq!(eval("is_some", &[some(Value::Null)]), Ok(Value::Bool(true)));
        assert_eq!(
            eval("or_default", &[some(Value::Int(7)), Value::Int(9)]),
            Ok(Value::Int(7))
        );
        assert_eq!(
            eval("or_default", &[Value::None, Value::Int(9)]),
            Ok(Value::Int(9))
        );
        assert_eq!(
            eval("ok", &[Value::Int(7)]),
            Ok(Value::Ok(Box::new(Value::Int(7))))
        );
        assert_eq!(
            eval("error", &[Value::Int(7)]),
            Ok(Value::Error(Box::new(Value::Int(7))))
        );
        assert_eq!(
            eval("is_ok", &[Value::Error(Box::new(Value::Null))]),
            Ok(Value::Bool(false))
        );
        assert_eq!(
            eval("variant", &[Value::Str("circle".to_owned()), Value::Int(3)]),
            Ok(Value::Variant("circle".to_owned(), Box::new(Value::Int(3))))
        );
        assert_eq!(
            error_code(eval("variant", &[Value::Int(3), Value::Null])),
            Some("E_TYPE")
        );
    }

    #[test]
    fn kind_covers_every_value_family() {
        let cases = [
            (Value::Null, "null"),
            (Value::Unit, "unit"),
            (Value::Bool(false), "bool"),
            (Value::Int(0), "int"),
            (Value::Float(0.0), "float"),
            (Value::Instant(0), "instant"),
            (Value::Str(String::new()), "string"),
            (Value::Bytes(Vec::new()), "bytes"),
            (Value::List(Vec::new()), "list"),
            (Value::Tuple(vec![Value::Null]), "tuple"),
            (record(&[]), "record"),
            (dict(&[]), "dict"),
            (Value::None, "option"),
            (Value::Ok(Box::new(Value::Null)), "result"),
            (
                Value::Variant("x".to_owned(), Box::new(Value::Null)),
                "variant",
            ),
        ];
        for (value, expected) in cases {
            assert_eq!(eval("kind", &[value]), Ok(Value::Str(expected.to_owned())));
        }
    }

    #[test]
    fn format_substitutes_and_escapes_braces() {
        let args = [
            Value::Str("a{{b}} {} {} {} {{}}".to_owned()),
            Value::Str("a{b}".to_owned()),
            Value::Int(-7),
            Value::Bool(true),
        ];
        assert_eq!(
            eval("format", &args),
            Ok(Value::Str("a{b} a{b} -7 true {}".to_owned()))
        );
        for args in [
            vec![Value::Str("{}".to_owned())],
            vec![Value::Str("plain".to_owned()), Value::Int(1)],
            vec![Value::Str("{".to_owned())],
            vec![Value::Str("}".to_owned())],
        ] {
            assert_eq!(error_code(eval("format", &args)), Some("E_TYPE"));
        }
    }

    #[test]
    fn tuple_accepts_one_through_64_and_refuses_the_limits() {
        assert_eq!(
            eval("tuple", &[Value::Int(1)]),
            Ok(Value::Tuple(vec![Value::Int(1)]))
        );
        let sixty_four = vec![Value::Null; 64];
        assert_eq!(eval("tuple", &sixty_four), Ok(Value::Tuple(sixty_four)));
        assert_eq!(error_code(eval("tuple", &[])), Some("E_RANGE"));
        assert_eq!(
            error_code(eval("tuple", &vec![Value::Null; 65])),
            Some("E_RANGE")
        );
    }

    #[test]
    fn check_accepts_a_member_and_refuses_a_nonmember() {
        let ty = Ty::int(i64::MIN, i64::MAX);
        let args = [Value::Int(1)];
        assert_eq!(
            call("check", &args, std::slice::from_ref(&ty)),
            Some(Ok(Value::Int(1)))
        );
        assert_eq!(
            call("check", &[Value::Str("x".to_owned())], &[ty])
                .and_then(Result::err)
                .map(|error| error.code),
            Some("E_TYPE")
        );
    }

    #[test]
    fn as_wraps_members_and_returns_none_for_nonmembers() {
        let ty = Ty::int(i64::MIN, i64::MAX);
        assert_eq!(
            call("as", &[Value::Int(1)], std::slice::from_ref(&ty)),
            Some(Ok(some(Value::Int(1))))
        );
        assert_eq!(
            call("as", &[Value::Str("x".to_owned())], &[ty]),
            Some(Ok(Value::None))
        );
    }

    #[test]
    fn list_access_handles_empty_and_outside_indices() {
        assert_eq!(eval("len", &[ints(&[1, 2])]), Ok(Value::Int(2)));
        assert_eq!(eval("len", &[dict(&[])]), Ok(Value::Int(0)));
        assert_eq!(
            eval("get", &[ints(&[4, 5]), Value::Int(1)]),
            Ok(some(Value::Int(5)))
        );
        assert_eq!(eval("get", &[ints(&[4]), Value::Int(-1)]), Ok(Value::None));
        assert_eq!(eval("get", &[ints(&[4]), Value::Int(1)]), Ok(Value::None));
        assert_eq!(eval("first", &[ints(&[])]), Ok(Value::None));
        assert_eq!(eval("last", &[ints(&[4, 5])]), Ok(some(Value::Int(5))));
        assert_eq!(eval("only", &[ints(&[4])]), Ok(some(Value::Int(4))));
        assert_eq!(eval("only", &[ints(&[4, 4])]), Ok(Value::None));
    }

    #[test]
    fn list_construction_and_replacement() {
        assert_eq!(
            eval("append", &[ints(&[1]), Value::Int(2)]),
            Ok(ints(&[1, 2]))
        );
        assert_eq!(eval("append", &[ints(&[]), Value::Int(2)]), Ok(ints(&[2])));
        assert_eq!(
            eval("extend", &[ints(&[1]), ints(&[2, 3])]),
            Ok(ints(&[1, 2, 3]))
        );
        assert_eq!(
            eval("set_at", &[ints(&[1, 2]), Value::Int(1), Value::Int(9)]),
            Ok(ints(&[1, 9]))
        );
        for index in [1, -1] {
            assert_eq!(
                error_code(eval(
                    "set_at",
                    &[ints(&[1]), Value::Int(index), Value::Int(9)]
                )),
                Some("E_INDEX")
            );
        }
    }

    #[test]
    fn slice_clamps_both_ends_and_handles_reversed_bounds() {
        assert_eq!(
            eval(
                "slice",
                &[ints(&[0, 1, 2, 3]), Value::Int(-9), Value::Int(99)]
            ),
            Ok(ints(&[0, 1, 2, 3]))
        );
        assert_eq!(
            eval(
                "slice",
                &[ints(&[0, 1, 2, 3]), Value::Int(1), Value::Int(3)]
            ),
            Ok(ints(&[1, 2]))
        );
        assert_eq!(
            eval("slice", &[ints(&[0, 1]), Value::Int(2), Value::Int(1)]),
            Ok(ints(&[]))
        );
    }

    #[test]
    fn search_reverse_flatten_and_unique_use_structural_equality() {
        let values = Value::List(vec![Value::Int(2), Value::Int(1), Value::Int(2)]);
        assert_eq!(
            eval("contains", &[values.clone(), Value::Int(2)]),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            eval("contains", &[values.clone(), Value::Int(3)]),
            Ok(Value::Bool(false))
        );
        assert_eq!(
            eval("index_of", &[values.clone(), Value::Int(2)]),
            Ok(some(Value::Int(0)))
        );
        assert_eq!(
            eval("index_of", &[values.clone(), Value::Int(3)]),
            Ok(Value::None)
        );
        assert_eq!(
            eval("reverse", std::slice::from_ref(&values)),
            Ok(ints(&[2, 1, 2]))
        );
        assert_eq!(eval("unique", &[values]), Ok(ints(&[2, 1])));
        let nested = Value::List(vec![ints(&[1, 2]), ints(&[]), ints(&[3])]);
        assert_eq!(eval("flatten", &[nested]), Ok(ints(&[1, 2, 3])));
        assert_eq!(error_code(eval("flatten", &[ints(&[1])])), Some("E_TYPE"));
    }

    #[test]
    fn sort_is_increasing_and_rejects_mixed_kinds() {
        assert_eq!(
            eval("sort", &[ints(&[3, 1, 2, 1])]),
            Ok(ints(&[1, 1, 2, 3]))
        );
        assert_eq!(eval("sort", &[ints(&[])]), Ok(ints(&[])));
        let mixed = Value::List(vec![Value::Int(1), Value::Str("x".to_owned())]);
        assert_eq!(error_code(eval("sort", &[mixed])), Some("E_TYPE"));
    }

    #[test]
    fn zip_enumerate_and_partition_preserve_positions() {
        assert_eq!(
            eval("zip", &[ints(&[1, 2, 3]), ints(&[4, 5])]),
            Ok(Value::List(vec![
                Value::Tuple(vec![Value::Int(1), Value::Int(4)]),
                Value::Tuple(vec![Value::Int(2), Value::Int(5)]),
            ]))
        );
        assert_eq!(
            eval("enumerate", &[ints(&[8, 9])]),
            Ok(Value::List(vec![
                record(&[("index", Value::Int(0)), ("item", Value::Int(8))]),
                record(&[("index", Value::Int(1)), ("item", Value::Int(9))]),
            ]))
        );
        assert_eq!(
            eval("partition", &[ints(&[1, 2, 3, 4, 5]), Value::Int(2)]),
            Ok(Value::List(vec![ints(&[1, 2]), ints(&[3, 4]), ints(&[5])]))
        );
        assert_eq!(
            eval("partition", &[ints(&[]), Value::Int(2)]),
            Ok(Value::List(vec![]))
        );
        for size in [0, -1] {
            assert_eq!(
                error_code(eval("partition", &[ints(&[1]), Value::Int(size)])),
                Some("E_RANGE")
            );
        }
    }

    #[test]
    fn range_follows_step_direction_and_stops_before_hi() {
        assert_eq!(
            eval("range", &[Value::Int(1), Value::Int(6), Value::Int(2)]),
            Ok(ints(&[1, 3, 5]))
        );
        assert_eq!(
            eval("range", &[Value::Int(5), Value::Int(0), Value::Int(-2)]),
            Ok(ints(&[5, 3, 1]))
        );
        assert_eq!(
            eval("range", &[Value::Int(1), Value::Int(5), Value::Int(-1)]),
            Ok(ints(&[]))
        );
        assert_eq!(
            eval(
                "range",
                &[
                    Value::Int(i64::MAX - 1),
                    Value::Int(i64::MAX),
                    Value::Int(2)
                ]
            ),
            Ok(ints(&[i64::MAX - 1]))
        );
        assert_eq!(
            error_code(eval(
                "range",
                &[Value::Int(0), Value::Int(1), Value::Int(0)]
            )),
            Some("E_DIV_ZERO")
        );
        assert_eq!(
            error_code(eval(
                "range",
                &[Value::Int(i64::MIN), Value::Int(i64::MAX), Value::Int(1)]
            )),
            Some("E_LIMIT")
        );
        assert_eq!(
            error_code(eval(
                "range",
                &[Value::Int(0), Value::Int(1_000_001), Value::Int(1)]
            )),
            Some("E_LIMIT")
        );
        assert_eq!(
            eval(
                "range",
                &[
                    Value::Int(i64::MIN),
                    Value::Int(i64::MIN),
                    Value::Int(i64::MIN)
                ]
            ),
            Ok(ints(&[]))
        );
    }

    #[test]
    fn sums_averages_and_extrema_cover_empty_and_overflow() {
        assert_eq!(eval("sum", &[ints(&[])]), Ok(Value::Int(0)));
        assert_eq!(eval("sum", &[ints(&[1, 2, 3])]), Ok(Value::Int(6)));
        assert_eq!(
            error_code(eval("sum", &[ints(&[i64::MAX, 1])])),
            Some("E_OVERFLOW")
        );
        let floats = Value::List(vec![Value::Float(1.0), Value::Float(2.0)]);
        assert_eq!(
            eval("sum", std::slice::from_ref(&floats)),
            Ok(Value::Float(3.0))
        );
        assert_eq!(eval("average", &[floats]), Ok(some(Value::Float(1.5))));
        assert_eq!(eval("average", &[Value::List(vec![])]), Ok(Value::None));
        assert_eq!(eval("min_of", &[ints(&[3, 1, 2])]), Ok(some(Value::Int(1))));
        assert_eq!(eval("max_of", &[ints(&[3, 1, 2])]), Ok(some(Value::Int(3))));
        assert_eq!(eval("min_of", &[ints(&[])]), Ok(Value::None));
    }

    #[test]
    fn dictionaries_are_ordered_and_last_duplicate_wins() {
        let value = dict(&[("b", Value::Int(2)), ("a", Value::Int(1))]);
        assert_eq!(
            eval("get", &[value.clone(), Value::Str("a".to_owned())]),
            Ok(some(Value::Int(1)))
        );
        assert_eq!(
            eval("get", &[value.clone(), Value::Str("x".to_owned())]),
            Ok(Value::None)
        );
        assert_eq!(
            eval("has", &[value.clone(), Value::Str("b".to_owned())]),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            eval("keys", std::slice::from_ref(&value)),
            Ok(Value::List(vec![
                Value::Str("a".to_owned()),
                Value::Str("b".to_owned())
            ]))
        );
        assert_eq!(
            eval("values", std::slice::from_ref(&value)),
            Ok(ints(&[1, 2]))
        );
        assert_eq!(
            eval("entries", std::slice::from_ref(&value)),
            Ok(Value::List(vec![
                record(&[
                    ("key", Value::Str("a".to_owned())),
                    ("value", Value::Int(1))
                ]),
                record(&[
                    ("key", Value::Str("b".to_owned())),
                    ("value", Value::Int(2))
                ]),
            ]))
        );
        let entries = Value::List(vec![
            record(&[
                ("key", Value::Str("a".to_owned())),
                ("value", Value::Int(1)),
            ]),
            record(&[
                ("key", Value::Str("a".to_owned())),
                ("value", Value::Int(9)),
            ]),
        ]);
        assert_eq!(
            eval("from_entries", &[entries]),
            Ok(dict(&[("a", Value::Int(9))]))
        );
    }

    #[test]
    fn dictionary_and_record_updates_are_not_recursive() {
        let left = dict(&[("a", Value::Int(1)), ("b", Value::Int(2))]);
        assert_eq!(
            eval(
                "put",
                &[left.clone(), Value::Str("c".to_owned()), Value::Int(3)]
            ),
            Ok(dict(&[
                ("a", Value::Int(1)),
                ("b", Value::Int(2)),
                ("c", Value::Int(3))
            ]))
        );
        assert_eq!(
            eval("without", &[left.clone(), Value::Str("a".to_owned())]),
            Ok(dict(&[("b", Value::Int(2))]))
        );
        let right = dict(&[("b", Value::Int(9))]);
        assert_eq!(
            eval("merge", &[left, right]),
            Ok(dict(&[("a", Value::Int(1)), ("b", Value::Int(9))]))
        );
        assert_eq!(
            eval(
                "merge",
                &[
                    record(&[("a", Value::Int(1))]),
                    record(&[("a", Value::Int(2))])
                ]
            ),
            Ok(record(&[("a", Value::Int(2))]))
        );
        assert_eq!(
            eval("to_dict", &[record(&[("a", Value::Int(1))])]),
            Ok(dict(&[("a", Value::Int(1))]))
        );
    }
}
