use super::{BILLION, UtcTimestamp};
use std::str::FromStr;
use time::Date;

/// Invalid calendar fields, offset, syntax, or V1 timestamp range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid UTC timestamp")]
pub struct ParseTimestampError;

impl UtcTimestamp {
    /// Parse an RFC 3339 timestamp with a four-digit year and explicit zone.
    pub fn parse_from_rfc3339(input: &str) -> Result<Self, ParseTimestampError> {
        Parser {
            rest: input,
            strict: true,
        }
        .parse()
        .ok_or(ParseTimestampError)
    }
}

impl FromStr for UtcTimestamp {
    type Err = ParseTimestampError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Parser {
            rest: input.trim_end(),
            strict: false,
        }
        .parse()
        .ok_or(ParseTimestampError)
    }
}

// The legacy serde reader accepts signed years, unpadded fields and UTC
// aliases. Keep that flexibility out of the strict evidence validator.
struct Parser<'a> {
    rest: &'a str,
    strict: bool,
}

impl<'a> Parser<'a> {
    fn spaces(&mut self) {
        if !self.strict {
            self.rest = self.rest.trim_start();
        }
    }

    fn digits(&mut self) -> Option<&'a str> {
        let n = self.rest.bytes().take_while(u8::is_ascii_digit).count();
        let (digits, rest) = self.rest.split_at_checked(n)?;
        self.rest = rest;
        (!digits.is_empty()).then_some(digits)
    }

    fn field(&mut self, separator: char) -> Option<u8> {
        if separator != ' ' {
            self.spaces();
        }
        self.rest = self.rest.strip_prefix(separator)?;
        self.spaces();
        let digits = self.digits()?;
        if digits.len() > 2 || (self.strict && digits.len() != 2) {
            return None;
        }
        digits.parse().ok()
    }

    fn date(&mut self) -> Option<Date> {
        self.spaces();
        let start = self.rest;
        let signed = !self.strict && start.starts_with(['+', '-']);
        if signed {
            self.rest = start.get(1..)?;
        }
        let digits = self.digits()?;
        if (!signed && digits.len() > 4) || (self.strict && digits.len() != 4) {
            return None;
        }
        let year = start
            .get(..start.len().checked_sub(self.rest.len())?)?
            .parse()
            .ok()?;
        if !(-262143..=262142).contains(&year) {
            return None;
        }
        let month = self.field('-')?.try_into().ok()?;
        Date::from_calendar_date(year, month, self.field('-')?).ok()
    }

    fn fraction(&mut self) -> Option<u32> {
        let Some(rest) = self.rest.strip_prefix('.') else {
            return Some(0);
        };
        self.rest = rest;
        // Chrono truncates extra decimal places, including for leap seconds.
        let digits = self.digits()?;
        let count = digits.len().min(9);
        let value = digits.get(..count)?.parse::<u32>().ok()?;
        let scale = 9_u32.checked_sub(u32::try_from(count).ok()?)?;
        value.checked_mul(10_u32.checked_pow(scale)?)
    }

    fn zone(&mut self) -> Option<i64> {
        self.spaces();
        let zone = self.rest;
        if zone.eq_ignore_ascii_case("Z") || (!self.strict && zone.eq_ignore_ascii_case("UTC")) {
            return Some(0);
        }
        let (sign, offset) = zone.split_at_checked(zone.chars().next()?.len_utf8())?;
        let (hh, tail) = offset.split_at_checked(2)?;
        let mm = if self.strict {
            tail.strip_prefix(':')?
        } else {
            tail.trim_start_matches(|c: char| c == ':' || c.is_whitespace())
        };
        if mm.len() != 2 || !hh.bytes().chain(mm.bytes()).all(|b| b.is_ascii_digit()) {
            return None;
        }
        let hours = hh.parse::<i64>().ok().filter(|h| *h < 24)?;
        let minutes = mm.parse::<i64>().ok().filter(|m| *m < 60)?;
        let seconds = hours
            .checked_mul(60)?
            .checked_add(minutes)?
            .checked_mul(60)?;
        match sign {
            "+" => Some(seconds),
            "-" | "−" => seconds.checked_neg(),
            _ => None,
        }
    }

    fn parse(mut self) -> Option<UtcTimestamp> {
        let date = self.date()?;
        let separator = self
            .rest
            .chars()
            .next()
            .filter(|c| matches!(c, 'T' | 't' | ' '))?;
        let hour = self.field(separator)?;
        let minute = self.field(':')?;
        let second = self.field(':')?;
        let (second, extra) = if second == 60 {
            (59, BILLION)
        } else {
            (second, 0)
        };
        let nanos = extra.checked_add(self.fraction()?)?;
        let local = date.with_hms(hour, minute, second).ok()?.assume_utc();
        UtcTimestamp::from_timestamp(local.unix_timestamp().checked_sub(self.zone()?)?, nanos)
    }
}
