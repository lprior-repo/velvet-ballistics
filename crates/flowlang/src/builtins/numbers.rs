//! Numeric built-ins. The specification is `docs/flowlang/spec.md`, Numbers.
use sha2::{Digest, Sha256};

use crate::ty::Ty;
use crate::value::Value;
use crate::value::scalar::{
    EvalError, EvalResult, div_ceil, div_floor, finite, float_text, round_to,
};

pub(crate) fn call(name: &str, args: &[Value], _types: &[Ty]) -> Option<Result<Value, EvalError>> {
    let result = match (name, args) {
        ("abs", [Value::Int(value)]) => value
            .checked_abs()
            .map_or_else(|| Err(EvalError::overflow()), |value| Ok(Value::Int(value))),
        ("abs", [Value::Float(value)]) => finite(value.abs()).map(Value::Float),
        ("min" | "max", [Value::Int(a), Value::Int(b)]) => {
            let value = if name == "min" {
                (*a).min(*b)
            } else {
                (*a).max(*b)
            };
            Ok(Value::Int(value))
        }
        ("min" | "max", [Value::Float(a), Value::Float(b)]) => {
            float_extremum(name == "max", *a, *b).map(Value::Float)
        }
        ("clamp", [Value::Int(value), Value::Int(lo), Value::Int(hi)]) => {
            clamp_integer(*value, *lo, *hi).map(Value::Int)
        }
        ("clamp", [Value::Float(value), Value::Float(lo), Value::Float(hi)]) => {
            clamp_float(*value, *lo, *hi).map(Value::Float)
        }
        ("div_exact", [Value::Int(a), Value::Int(b)]) => div_exact(*a, *b).map(Value::Int),
        ("div_floor", [Value::Int(a), Value::Int(b)]) => div_floor(*a, *b).map(Value::Int),
        ("div_ceil", [Value::Int(a), Value::Int(b)]) => div_ceil(*a, *b).map(Value::Int),
        ("pow", [Value::Int(a), Value::Int(b)]) => power(*a, *b).map(Value::Int),
        ("sqrt", [Value::Float(value)]) if *value >= 0.0 => finite(value.sqrt()).map(Value::Float),
        ("to_float", [Value::Int(value)]) => Ok(Value::Float(integer_float(*value))),
        ("to_float", [Value::Float(value)]) => Ok(Value::Float(*value)),
        ("floor", [Value::Float(value)]) => integer_result(value.floor()),
        ("ceil", [Value::Float(value)]) => integer_result(value.ceil()),
        ("round", [Value::Float(value)]) => integer_result(value.round_ties_even()),
        ("round_to", [Value::Float(value), Value::Int(digits)]) => {
            round_to(*value, *digits).map(Value::Float)
        }
        ("decimal", [Value::Int(value)]) => Ok(Value::Str(value.to_string())),
        ("radix", [Value::Int(value), Value::Int(base)]) => radix(*value, *base).map(Value::Str),
        ("fixed", [Value::Float(value), Value::Int(digits)]) => {
            fixed_text(*value, *digits).map(Value::Str)
        }
        ("float_text", [Value::Float(value)]) => Ok(Value::Str(float_text(*value))),
        ("parse_int", [Value::Str(text)]) => Ok(optional(parse_int(text).map(Value::Int))),
        ("parse_float", [Value::Str(text)]) => Ok(optional(parse_float(text).map(Value::Float))),
        ("mix", [Value::Int(seed), Value::Int(index)]) => mix(*seed, *index).map(Value::Int),
        ("bare", [value @ (Value::Int(_) | Value::Float(_))]) => Ok(value.clone()),
        (
            "abs" | "min" | "max" | "clamp" | "div_exact" | "div_floor" | "div_ceil" | "pow"
            | "sqrt" | "to_float" | "floor" | "ceil" | "round" | "round_to" | "decimal" | "radix"
            | "fixed" | "float_text" | "parse_int" | "parse_float" | "mix" | "bare",
            _,
        ) => Err(EvalError::ty()),
        _ => return None,
    };
    Some(result)
}

fn float_extremum(greatest: bool, a: f64, b: f64) -> EvalResult<f64> {
    let a = finite(a)?;
    let b = finite(b)?;
    finite(if greatest { a.max(b) } else { a.min(b) })
}

fn clamp_integer(value: i64, lo: i64, hi: i64) -> EvalResult<i64> {
    if lo > hi {
        Err(EvalError::range())
    } else {
        Ok(value.clamp(lo, hi))
    }
}

fn clamp_float(value: f64, lo: f64, hi: f64) -> EvalResult<f64> {
    let value = finite(value)?;
    let lo = finite(lo)?;
    let hi = finite(hi)?;
    if !(lo <= hi) {
        return Err(EvalError::range());
    }
    finite(value.clamp(lo, hi))
}

fn div_exact(a: i64, b: i64) -> EvalResult<i64> {
    if b == 0 {
        return Err(EvalError::div_zero());
    }
    let dividend = i128::from(a);
    let divisor = i128::from(b);
    let quotient = dividend
        .checked_div(divisor)
        .ok_or_else(EvalError::overflow)?;
    let remainder = dividend
        .checked_rem(divisor)
        .ok_or_else(EvalError::overflow)?;
    if remainder != 0 {
        return Err(EvalError::range());
    }
    i64::try_from(quotient).map_err(|_| EvalError::overflow())
}

fn power(base: i64, exponent: i64) -> EvalResult<i64> {
    let exponent = u32::try_from(exponent).map_err(|_| EvalError::range())?;
    if exponent > 63 {
        return Err(EvalError::range());
    }
    // Keep intermediate magnitudes within u64 so valid i64::MIN results work.
    let negative = base < 0 && exponent % 2 == 1;
    let mut factor = base.unsigned_abs();
    let mut result = 1_u64;
    let mut remaining = exponent;
    while remaining != 0 {
        if remaining % 2 == 1 {
            result = result.checked_mul(factor).ok_or_else(EvalError::overflow)?;
        }
        remaining /= 2;
        if remaining != 0 {
            factor = factor.checked_mul(factor).ok_or_else(EvalError::overflow)?;
        }
    }
    let signed = if negative {
        i128::from(result).checked_neg()
    } else {
        Some(i128::from(result))
    };
    signed
        .and_then(|value| i64::try_from(value).ok())
        .ok_or_else(EvalError::overflow)
}

fn integer_result(value: f64) -> EvalResult<Value> {
    if !value.is_finite()
        || value < -9_223_372_036_854_775_808.0
        || value >= 9_223_372_036_854_775_808.0
    {
        return Err(EvalError::overflow());
    }
    let integer = value as i128;
    i64::try_from(integer)
        .map(Value::Int)
        .map_err(|_| EvalError::overflow())
}

fn radix(value: i64, base: i64) -> EvalResult<String> {
    if !(2..=36).contains(&base) {
        return Err(EvalError::range());
    }
    let negative = value < 0;
    let mut remaining = if negative {
        -i128::from(value)
    } else {
        i128::from(value)
    };
    let base = i128::from(base);
    let mut digits = Vec::new();
    loop {
        let digit = usize::try_from(remaining % base).map_err(|_| EvalError::overflow())?;
        let encoded = b"0123456789abcdefghijklmnopqrstuvwxyz"
            .get(digit)
            .ok_or_else(EvalError::range)?;
        digits.push(char::from(*encoded));
        remaining /= base;
        if remaining == 0 {
            break;
        }
    }
    let mut text = String::new();
    if negative {
        text.push('-');
    }
    text.extend(digits.iter().rev());
    Ok(text)
}

fn parse_int(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let digits = match bytes {
        [b'-', rest @ ..] => rest,
        _ => bytes,
    };
    match digits {
        [b'0'] => {
            if bytes.first() == Some(&b'-') {
                None
            } else {
                Some(0)
            }
        }
        [b'1'..=b'9', rest @ ..] if rest.iter().all(u8::is_ascii_digit) => text.parse().ok(),
        _ => None,
    }
}

fn parse_float(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    let mut at = usize::from(bytes.first() == Some(&b'-'));
    match bytes.get(at) {
        Some(b'0') => at += 1,
        Some(b'1'..=b'9') => {
            at += 1;
            while matches!(bytes.get(at), Some(b'0'..=b'9')) {
                at += 1;
            }
        }
        _ => return None,
    }
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        let start = at;
        while matches!(bytes.get(at), Some(b'0'..=b'9')) {
            at += 1;
        }
        if at == start {
            return None;
        }
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        at += 1;
        if matches!(bytes.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        let start = at;
        while matches!(bytes.get(at), Some(b'0'..=b'9')) {
            at += 1;
        }
        if at == start {
            return None;
        }
    }
    if at != bytes.len() {
        return None;
    }
    finite(text.parse().ok()?).ok()
}

fn mix(seed: i64, index: i64) -> EvalResult<i64> {
    let encoding = Value::List(vec![Value::Int(seed), Value::Int(index)]).encode();
    digest_int(&encoding)
}

fn digest_int(encoding: &[u8]) -> EvalResult<i64> {
    let digest = Sha256::digest(encoding);
    let bytes: [u8; 8] = digest
        .get(..8)
        .ok_or_else(EvalError::overflow)?
        .try_into()
        .map_err(|_| EvalError::overflow())?;
    let value = u64::from_be_bytes(bytes) & (u64::MAX >> 1);
    i64::try_from(value).map_err(|_| EvalError::overflow())
}

fn optional(value: Option<Value>) -> Value {
    value.map_or(Value::None, |value| Value::Some(Box::new(value)))
}

// Round an i64 directly to binary64, including ties to even at 53 bits.
fn integer_float(value: i64) -> f64 {
    value.to_string().parse().unwrap_or(f64::NAN)
}

fn fixed_text(value: f64, digits: i64) -> EvalResult<String> {
    if !(0..=15).contains(&digits) {
        return Err(EvalError::range());
    }
    let value = finite(value)?;
    let places = usize::try_from(digits).map_err(|_| EvalError::range())?;
    Ok(format!("{value:.places$}"))
}
