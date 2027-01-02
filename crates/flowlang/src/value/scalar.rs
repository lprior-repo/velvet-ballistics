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

/// Structural equality for every value, including values of joined types.
/// Different alternatives are unequal rather than a runtime type error.
#[must_use]
pub fn equal(a: &Value, b: &Value) -> bool {
    a == b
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
    let divisor = i128::from(b);
    let remainder = i128::from(a)
        .checked_rem(divisor)
        .ok_or_else(EvalError::overflow)?;
    let adjusted = if remainder < 0 {
        remainder
            .checked_add(divisor.abs())
            .ok_or_else(EvalError::overflow)?
    } else {
        remainder
    };
    i64::try_from(adjusted).map_err(|_| EvalError::overflow())
}

pub fn div_floor(a: i64, b: i64) -> EvalResult<i64> {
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
    let adjusted = if remainder != 0 && (dividend < 0) != (divisor < 0) {
        quotient.checked_sub(1).ok_or_else(EvalError::overflow)?
    } else {
        quotient
    };
    i64::try_from(adjusted).map_err(|_| EvalError::overflow())
}

pub fn div_ceil(a: i64, b: i64) -> EvalResult<i64> {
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
    let adjusted = if remainder != 0 && (dividend < 0) == (divisor < 0) {
        quotient.checked_add(1).ok_or_else(EvalError::overflow)?
    } else {
        quotient
    };
    i64::try_from(adjusted).map_err(|_| EvalError::overflow())
}

/// The shortest fixed or exponent spelling that round-trips to this binary64 value.
#[must_use]
pub fn float_text(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    let mut shortest = value.to_string();
    let exponent = format!("{value:e}");
    if exponent.len() < shortest.len() {
        shortest = exponent.clone();
    }
    if let Some(whole) = whole_mantissa(&exponent)
        && whole.len() < shortest.len()
    {
        shortest = whole;
    }
    shortest
}

/// Move the decimal point behind all significant digits, adjusting the exponent.
fn whole_mantissa(scientific: &str) -> Option<String> {
    let (mantissa, exponent) = scientific.split_once('e')?;
    let exponent = exponent.parse::<i32>().ok()?;
    let (sign, unsigned) = mantissa
        .strip_prefix('-')
        .map_or(("", mantissa), |rest| ("-", rest));
    let (whole, fraction) = unsigned
        .split_once('.')
        .map_or((unsigned, ""), |parts| parts);
    let digits = whole.to_owned() + fraction;
    let places = i32::try_from(fraction.len()).ok()?;
    let adjusted = exponent.checked_sub(places)?;
    Some(format!("{sign}{digits}e{adjusted}"))
}

/// Round a binary64 value to decimal places using an exact decimal midpoint rule.
pub fn round_to(value: f64, digits: i64) -> EvalResult<f64> {
    if !(-15..=15).contains(&digits) {
        return Err(EvalError::range());
    }
    let value = finite(value)?;
    if value == 0.0 {
        return Ok(0.0);
    }
    let places = i32::try_from(digits).map_err(|_| EvalError::range())?;
    if places >= 0 {
        let precision = usize::try_from(places).map_err(|_| EvalError::range())?;
        return format!("{value:.precision$}")
            .parse::<f64>()
            .map_err(|_| EvalError::overflow())
            .and_then(finite);
    }

    let scientific = format!("{value:e}");
    let exponent = scientific
        .split_once('e')
        .ok_or_else(EvalError::overflow)?
        .1
        .parse::<i32>()
        .map_err(|_| EvalError::overflow())?;
    let precision = exponent
        .checked_add(places)
        .ok_or_else(EvalError::overflow)?;
    if precision < -1 {
        return Ok(0.0);
    }
    if precision == -1 {
        // Only zero and one unit at the requested decimal place remain.
        // At the midpoint zero wins because its coefficient is even.
        let unit = 10_f64.powi(places.checked_neg().ok_or_else(EvalError::overflow)?);
        let midpoint = unit / 2.0;
        return if value.abs() > midpoint {
            finite(if value.is_sign_negative() {
                -unit
            } else {
                unit
            })
        } else {
            Ok(0.0)
        };
    }
    let precision = usize::try_from(precision).map_err(|_| EvalError::range())?;
    format!("{value:.precision$e}")
        .parse::<f64>()
        .map_err(|_| EvalError::overflow())
        .and_then(finite)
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
        weekday: days.saturating_add(4).rem_euclid(7),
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
        2 if year.rem_euclid(400) == 0
            || (year.rem_euclid(4) == 0 && year.rem_euclid(100) != 0) =>
        {
            29
        }
        2 => 28,
        _ => 0,
    }
}

// Howard Hinnant's civil calendar algorithms, with the epoch at 1970-01-01.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year.saturating_sub(i64::from(month <= 2));
    let era = y.div_euclid(400);
    let yoe = y.saturating_sub(era.saturating_mul(400));
    let mp = month.saturating_add(if month > 2 { -3 } else { 9 });
    let doy = mp
        .saturating_mul(153)
        .saturating_add(2)
        .div_euclid(5)
        .saturating_add(day)
        .saturating_sub(1);
    let doe = yoe
        .saturating_mul(365)
        .saturating_add(yoe / 4)
        .saturating_sub(yoe / 100)
        .saturating_add(doy);
    era.saturating_mul(146_097)
        .saturating_add(doe)
        .saturating_sub(719_468)
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let doe = z.saturating_sub(era.saturating_mul(146_097));
    let yoe = doe
        .saturating_sub(doe / 1_460)
        .saturating_add(doe / 36_524)
        .saturating_sub(doe / 146_096)
        .div_euclid(365);
    let mut year = yoe.saturating_add(era.saturating_mul(400));
    let doy = doe.saturating_sub(
        yoe.saturating_mul(365)
            .saturating_add(yoe / 4)
            .saturating_sub(yoe / 100),
    );
    let mp = doy.saturating_mul(5).saturating_add(2).div_euclid(153);
    let day = doy
        .saturating_sub(mp.saturating_mul(153).saturating_add(2).div_euclid(5))
        .saturating_add(1);
    let month = mp.saturating_add(if mp < 10 { 3 } else { -9 });
    year = year.saturating_add(i64::from(month <= 2));
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::{EvalError, div_ceil, div_floor, equal, euclid_rem, float_text, round_to};
    use crate::value::Value;
    use proptest::prelude::*;

    #[test]
    fn operators_division_table_matches_spec() {
        for (a, b, floor, ceil, remainder) in [
            (7, 3, 2, 3, 1),
            (-7, 3, -3, -2, 2),
            (7, -3, -3, -2, 1),
            (-7, -3, 2, 3, 2),
        ] {
            assert_eq!(div_floor(a, b), Ok(floor));
            assert_eq!(div_ceil(a, b), Ok(ceil));
            assert_eq!(euclid_rem(a, b), Ok(remainder));
        }
    }

    #[test]
    fn division_edges_match_i128_reference() {
        assert_eq!(div_floor(-7, 2), Ok(-4));
        assert_eq!(div_floor(-7, -2), Ok(3));
        assert_eq!(div_ceil(-7, -2), Ok(4));
        assert_eq!(div_ceil(i64::MIN, 1), Ok(i64::MIN));
        assert_eq!(div_ceil(5, i64::MIN), Ok(0));
        assert_eq!(euclid_rem(i64::MIN, -1), Ok(0));
        assert_eq!(div_floor(0, 0), Err(EvalError::div_zero()));
        assert_eq!(div_ceil(0, 0), Err(EvalError::div_zero()));
        assert_eq!(euclid_rem(0, 0), Err(EvalError::div_zero()));
    }

    #[test]
    fn exact_rounding_and_shortest_float_text() {
        assert_eq!(round_to(1.115, 2), Ok(1.11));
        assert_eq!(round_to(1.125, 2), Ok(1.12));
        assert_eq!(round_to(1e300, 15), Ok(1e300));
        assert_eq!(float_text(1e300), "1e300");
        assert_eq!(float_text(5e-324), "5e-324");
        assert_eq!(float_text(0.00123), "123e-5");
        assert_eq!(float_text(1.5e10), "15e9");
        assert_eq!(float_text(1000.0), "1e3");
        assert_eq!(float_text(100.0), "100");
        assert_eq!(float_text(0.1), "0.1");
        assert_eq!(float_text(0.0), "0");
        assert!(float_text(1e300).len() <= 32);
        assert!(float_text(5e-324).len() <= 32);
        for text in ["0", "1", "0.01", "1.2345678901234567", "1e20", "5e-324"] {
            let value = text.parse::<f64>().unwrap_or(f64::NAN);
            assert_eq!(float_text(value).parse::<f64>(), Ok(value));
            assert!(float_text(value).len() <= 32);
        }
    }

    #[test]
    fn equality_is_total_across_alternatives() {
        assert!(!equal(&Value::None, &Value::Some(Box::new(Value::Int(1)))));
        assert!(!equal(
            &Value::Ok(Box::new(Value::Int(1))),
            &Value::Error(Box::new(Value::Int(1)))
        ));
        assert!(!equal(&Value::Int(1), &Value::Float(1.0)));
        assert!(equal(&Value::None, &Value::None));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]
        #[test]
        fn division_matches_i128_reference(a in any::<i64>(), b in any::<i64>()) {
            if b == 0 {
                prop_assert_eq!(div_floor(a, b), Err(EvalError::div_zero()));
                prop_assert_eq!(div_ceil(a, b), Err(EvalError::div_zero()));
                prop_assert_eq!(euclid_rem(a, b), Err(EvalError::div_zero()));
            } else {
            let wide_a = i128::from(a);
            let wide_b = i128::from(b);
            let truncated = wide_a.checked_div(wide_b).unwrap_or(0);
            let remainder = wide_a.checked_rem(wide_b).unwrap_or(0);
            let floor = truncated
                .checked_sub(i128::from(remainder != 0 && (wide_a < 0) != (wide_b < 0)))
                .unwrap_or(truncated);
            let ceil = truncated
                .checked_add(i128::from(remainder != 0 && (wide_a < 0) == (wide_b < 0)))
                .unwrap_or(truncated);
            let euclidean = if remainder < 0 {
                remainder.checked_add(wide_b.abs()).unwrap_or(remainder)
            } else {
                remainder
            };
            let expected = |value: i128| i64::try_from(value).map_err(|_| EvalError::overflow());
            prop_assert_eq!(div_floor(a, b), expected(floor));
            prop_assert_eq!(div_ceil(a, b), expected(ceil));
            prop_assert_eq!(euclid_rem(a, b), expected(euclidean));
            }
        }

        #[test]
        fn float_text_is_short_and_round_trips(value in any::<f64>()) {
            if value.is_finite() {
                let value = if value == 0.0 { 0.0 } else { value };
                let text = float_text(value);
                prop_assert!(text.len() <= 32);
                prop_assert_eq!(text.parse::<f64>(), Ok(value));
            }
        }
    }
}
