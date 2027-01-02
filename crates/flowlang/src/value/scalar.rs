//! Shared exact numeric and UTC time operations for values and built-ins.
use crate::value::{MAX_INSTANT, MIN_INSTANT, Value};
use std::fmt;

/// An operation the checker should have excluded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvalError {
    pub code: &'static str,
    pub message: &'static str,
}

impl EvalError {
    #[must_use]
    pub const fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }

    #[must_use]
    pub const fn overflow() -> Self {
        Self::new("E_OVERFLOW", "numeric result does not fit")
    }

    #[must_use]
    pub const fn div_zero() -> Self {
        Self::new("E_DIV_ZERO", "divisor is zero")
    }

    #[must_use]
    pub const fn range() -> Self {
        Self::new("E_RANGE", "operand is outside its required range")
    }

    #[must_use]
    pub const fn index() -> Self {
        Self::new("E_INDEX", "index is outside the value")
    }

    #[must_use]
    pub const fn ty() -> Self {
        Self::new("E_TYPE", "operand has the wrong kind")
    }

    #[must_use]
    pub const fn unknown() -> Self {
        Self::new("E_UNKNOWN", "unknown name")
    }
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for EvalError {}

pub type EvalResult<T> = Result<T, EvalError>;

/// Total ordering shared by equality, sorting and relational operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Order {
    Less,
    Equal,
    Greater,
}

pub fn compare(a: &Value, b: &Value) -> EvalResult<Order> {
    let ordering = match (a, b) {
        (Value::Null, Value::Null) | (Value::Unit, Value::Unit) | (Value::None, Value::None) => {
            std::cmp::Ordering::Equal
        }
        (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
        (Value::Int(a), Value::Int(b)) => a.cmp(b),
        (Value::Float(a), Value::Float(b)) => a.total_cmp(b),
        (Value::Str(a), Value::Str(b)) => a.chars().cmp(b.chars()),
        (Value::Bytes(a), Value::Bytes(b)) => a.cmp(b),
        (Value::Instant(a), Value::Instant(b)) => a.cmp(b),
        (Value::List(a), Value::List(b)) | (Value::Tuple(a), Value::Tuple(b)) => {
            return compare_lists(a, b);
        }
        (Value::Record(a), Value::Record(b)) | (Value::Dict(a), Value::Dict(b)) => {
            return compare_maps(a, b);
        }
        (Value::Some(a), Value::Some(b))
        | (Value::Ok(a), Value::Ok(b))
        | (Value::Error(a), Value::Error(b)) => return compare(a, b),
        (Value::Variant(an, a), Value::Variant(bn, b)) => {
            return match an.cmp(bn) {
                std::cmp::Ordering::Equal => compare(a, b),
                other => Ok(from_std(other)),
            };
        }
        _ => return Err(EvalError::ty()),
    };
    Ok(from_std(ordering))
}

fn from_std(order: std::cmp::Ordering) -> Order {
    match order {
        std::cmp::Ordering::Less => Order::Less,
        std::cmp::Ordering::Equal => Order::Equal,
        std::cmp::Ordering::Greater => Order::Greater,
    }
}

fn compare_lists(a: &[Value], b: &[Value]) -> EvalResult<Order> {
    for (left, right) in a.iter().zip(b) {
        let order = compare(left, right)?;
        if order != Order::Equal {
            return Ok(order);
        }
    }
    Ok(from_std(a.len().cmp(&b.len())))
}

fn compare_maps(
    a: &std::collections::BTreeMap<String, Value>,
    b: &std::collections::BTreeMap<String, Value>,
) -> EvalResult<Order> {
    for ((ak, av), (bk, bv)) in a.iter().zip(b) {
        let key_order = from_std(ak.cmp(bk));
        if key_order != Order::Equal {
            return Ok(key_order);
        }
        let order = compare(av, bv)?;
        if order != Order::Equal {
            return Ok(order);
        }
    }
    Ok(from_std(a.len().cmp(&b.len())))
}

pub fn finite(value: f64) -> EvalResult<f64> {
    if value.is_finite() {
        Ok(if value == 0.0 { 0.0 } else { value })
    } else {
        Err(EvalError::overflow())
    }
}

pub fn euclid_rem(a: i64, b: i64) -> EvalResult<i64> {
    if b == 0 {
        return Err(EvalError::div_zero());
    }
    a.checked_rem_euclid(b)
        .or_else(|| a.checked_rem(b).map(|r| if r < 0 { r.saturating_add(b.abs()) } else { r }))
        .ok_or_else(EvalError::overflow)
}

pub fn div_floor(a: i64, b: i64) -> EvalResult<i64> {
    if b == 0 {
        return Err(EvalError::div_zero());
    }
    a.checked_div_euclid(b)
        .map(|q| if (a < 0) != (b < 0) && a.checked_rem(b).is_some_and(|r| r != 0) { q.saturating_sub(1) } else { q })
        .ok_or_else(EvalError::overflow)
}

pub fn div_ceil(a: i64, b: i64) -> EvalResult<i64> {
    div_floor(a, b.checked_neg().ok_or_else(EvalError::overflow)?)
        .and_then(|q| q.checked_neg().ok_or_else(EvalError::overflow))
}

/// Rust's shortest round-tripping binary64 spelling, canonicalized to JSON form.
#[must_use]
pub fn float_text(value: f64) -> String {
    let mut text = value.to_string();
    if value == 0.0 {
        return "0.0".to_owned();
    }
    if let Some((mantissa, exponent)) = text.split_once('e') {
        let exp = exponent.parse::<i32>().unwrap_or(0);
        text = scientific(mantissa, exp);
    } else if !text.contains('.') {
        text.push_str(".0");
    }
    text
}

fn scientific(mantissa: &str, exponent: i32) -> String {
    // serde_json uses the same shortest digits; its Display form chooses the
    // conventional decimal/exponent layout without losing round-trip identity.
    let mut normalized = String::from(mantissa);
    if !normalized.contains('.') {
        normalized.push_str(".0");
    }
    normalized.push('e');
    normalized.push_str(&exponent.to_string());
    normalized
}

/// Round a binary64 value to decimal places using an exact decimal midpoint rule.
pub fn round_to(value: f64, digits: i64) -> EvalResult<f64> {
    if !(-15..=15).contains(&digits) {
        return Err(EvalError::range());
    }
    let factor = 10_f64.powi(i32::try_from(digits).map_err(|_| EvalError::range())?);
    let scaled = finite(value * factor)?;
    finite(scaled.round_ties_even() / factor)
}

/// Civil calendar conversion, with no dependency on locale or a clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateParts {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    pub weekday: i64,
}

pub fn instant_parts(seconds: i64) -> EvalResult<DateParts> {
    if !(MIN_INSTANT..=MAX_INSTANT).contains(&seconds) {
        return Err(EvalError::range());
    }
    let days = seconds.div_euclid(86_400);
    let day_seconds = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    Ok(DateParts {
        year,
        month,
        day,
        hour: day_seconds.div_euclid(3_600),
        minute: day_seconds.rem_euclid(3_600).div_euclid(60),
        second: day_seconds.rem_euclid(60),
        weekday: (days + 4).rem_euclid(7),
    })
}

pub fn parts_instant(parts: DateParts) -> EvalResult<i64> {
    if !(1..=9999).contains(&parts.year)
        || !(1..=12).contains(&parts.month)
        || parts.day < 1
        || parts.day > days_in_month(parts.year, parts.month)
        || !(0..=23).contains(&parts.hour)
        || !(0..=59).contains(&parts.minute)
        || !(0..=59).contains(&parts.second)
    {
        return Err(EvalError::range());
    }
    let days = days_from_civil(parts.year, parts.month, parts.day);
    let seconds = days
        .checked_mul(86_400)
        .and_then(|n| n.checked_add(parts.hour.checked_mul(3_600)?))
        .and_then(|n| n.checked_add(parts.minute.checked_mul(60)?))
        .and_then(|n| n.checked_add(parts.second))
        .ok_or_else(EvalError::overflow)?;
    if (MIN_INSTANT..=MAX_INSTANT).contains(&seconds) {
        Ok(seconds)
    } else {
        Err(EvalError::range())
    }
}

#[must_use]
pub fn instant_text(seconds: i64) -> Option<String> {
    let p = instant_parts(seconds).ok()?;
    Some(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        p.year, p.month, p.day, p.hour, p.minute, p.second
    ))
}

pub fn parse_instant(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != 20
        || bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || bytes.get(10) != Some(&b'T')
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
        || bytes.get(19) != Some(&b'Z')
    {
        return None;
    }
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = bytes.get(range)?;
        if !part.iter().all(u8::is_ascii_digit) {
            return None;
        }
        std::str::from_utf8(part).ok()?.parse().ok()
    };
    parts_instant(DateParts {
        year: number(0..4)?,
        month: number(5..7)?,
        day: number(8..10)?,
        hour: number(11..13)?,
        minute: number(14..16)?,
        second: number(17..19)?,
        weekday: 0,
    })
    .ok()
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year.rem_euclid(400) == 0 || (year.rem_euclid(4) == 0 && year.rem_euclid(100) != 0) => 29,
        2 => 28,
        _ => 0,
    }
}

// Howard Hinnant's civil calendar algorithms, with the epoch at 1970-01-01.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    (year, month, day)
}
