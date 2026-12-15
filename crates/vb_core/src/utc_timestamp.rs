//! UTC wall-clock timestamps for lifecycle diagnostics and durable journals.
//! Scheduling and replay continue to use the runtime's logical clock.

mod parse;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::fmt;
use time::UtcDateTime;

pub use parse::ParseTimestampError;

const BILLION: u32 = 1_000_000_000;

/// A UTC instant with the same string encoding and range as the V1 journal.
///
/// The final second of a minute can carry an extra billion nanoseconds to
/// distinguish a leap second from the following minute, even during ordering.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UtcTimestamp {
    seconds: i64,
    nanos: u32,
}

impl UtcTimestamp {
    pub const UNIX_EPOCH: Self = Self {
        seconds: 0,
        nanos: 0,
    };

    /// Sample the system wall clock at an I/O boundary.
    pub fn now() -> Self {
        let now = UtcDateTime::now();
        Self {
            seconds: now.unix_timestamp(),
            nanos: now.nanosecond(),
        }
    }

    /// Seconds since the epoch plus a nonnegative fraction, including leap seconds.
    pub fn from_timestamp(seconds: i64, nanos: u32) -> Option<Self> {
        // Inclusive range from -262143-01-01 through +262142-12-31 UTC.
        if !(-8_334_601_228_800..=8_210_266_876_799).contains(&seconds)
            || nanos >= 2_000_000_000
            || (nanos >= BILLION && seconds.rem_euclid(60) != 59)
        {
            return None;
        }
        Some(Self { seconds, nanos })
    }

    pub fn from_timestamp_millis(millis: i64) -> Option<Self> {
        let fraction = u32::try_from(millis.rem_euclid(1000)).ok()?;
        Self::from_timestamp(millis.div_euclid(1000), fraction.checked_mul(1_000_000)?)
    }

    pub fn timestamp(self) -> i64 {
        self.seconds
    }

    pub fn timestamp_subsec_nanos(self) -> u32 {
        self.nanos
    }

    pub fn timestamp_millis(self) -> i64 {
        self.seconds
            .saturating_mul(1000)
            .saturating_add(i64::from(self.nanos / 1_000_000))
    }

    /// CLI rendering uses an explicit offset. Journal serialization uses Z.
    pub fn to_rfc3339(self) -> String {
        Render(self, 'T', "+00:00").to_string()
    }
}

struct Render(UtcTimestamp, char, &'static str);

impl fmt::Display for Render {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let date = UtcDateTime::from_unix_timestamp(self.0.seconds).map_err(|_| fmt::Error)?;
        let (year, month, day) = date.to_calendar_date();
        let (hour, minute, second) = date.as_hms();
        let second = if self.0.nanos >= BILLION { 60 } else { second };
        if (0..=9999).contains(&year) {
            write!(f, "{year:04}")?;
        } else {
            write!(f, "{year:+05}")?;
        }
        write!(
            f,
            "-{:02}-{day:02}{}{hour:02}:{minute:02}:{second:02}",
            u8::from(month),
            self.1
        )?;
        write_fraction(f, self.0.nanos % BILLION)?;
        f.write_str(self.2)
    }
}

fn write_fraction(f: &mut fmt::Formatter<'_>, nanos: u32) -> fmt::Result {
    match nanos {
        0 => Ok(()),
        n if n.is_multiple_of(1_000_000) => write!(f, ".{:03}", n / 1_000_000),
        n if n.is_multiple_of(1000) => write!(f, ".{:06}", n / 1000),
        n => write!(f, ".{n:09}"),
    }
}

impl fmt::Debug for UtcTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&Render(*self, 'T', "Z"), f)
    }
}

impl fmt::Display for UtcTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&Render(*self, ' ', " UTC"), f)
    }
}

impl Serialize for UtcTimestamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&Render(*self, 'T', "Z"))
    }
}

struct Visitor;

impl de::Visitor<'_> for Visitor {
    type Value = UtcTimestamp;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a UTC timestamp with a time zone")
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        value.parse().map_err(E::custom)
    }
}

impl<'de> Deserialize<'de> for UtcTimestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(Visitor)
    }
}
