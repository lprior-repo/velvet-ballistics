//! Trusted host boundary and a deterministic scripted host.
use super::runtime::{Admission, Config, Event, Outcome, Problem, Refusal, Request, SettleAnswer};
use crate::value::Value;
use std::collections::{BTreeMap, VecDeque};

/// Authority and mutation facts for one operation alias.
#[derive(Clone, Debug)]
pub struct Grant {
    pub alias: String,
    pub mutates: bool,
    pub deduplicates: bool,
    pub uncertain: bool,
    pub in_force: bool,
}

impl Grant {
    #[must_use]
    pub fn new(alias: impl Into<String>) -> Self {
        Self {
            alias: alias.into(),
            mutates: false,
            deduplicates: false,
            uncertain: false,
            in_force: true,
        }
    }
}

/// What the host needs from a suspended run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitFor {
    Observation,
    Deadline(i64),
}

/// All untrusted or changing facts cross this boundary.
pub trait Host {
    fn admit(&mut self, input: &Value, config: &Config) -> Result<Admission, Refusal>;
    fn grant(&mut self, request: &Request) -> Result<Grant, Refusal>;
    fn dispatch(&mut self, request: &Request) -> Result<(), HostError>;
    fn next_event(&mut self, now_ms: i64) -> Result<Option<Event>, HostError>;
    /// Whether an idle host may advance directly to the next recorded deadline.
    fn automatic_time(&self) -> bool {
        false
    }
    /// A uniform draw in `0..upper`, or the full `u64` range when upper is zero.
    fn draw(&mut self, upper: u64) -> Result<u64, HostError>;
    fn observe(&mut self, kind: &str) -> Result<Value, HostError>;
    fn settle(&mut self, request: &Request) -> Result<SettleAnswer, HostError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostError {
    Refused(Refusal),
    Diverged,
    Capacity,
    Adapter(String),
}

/// A reproducible host. Events and grants are supplied explicitly; random values
/// come only from the seed. No system clock, environment or thread scheduling is read.
#[derive(Clone, Debug)]
pub struct ScriptHost {
    seed: u64,
    draws: u64,
    events: VecDeque<Event>,
    grants: BTreeMap<String, Grant>,
    admission: Admission,
    pub automatic_time: bool,
    pub observations: BTreeMap<String, VecDeque<Value>>,
}

impl ScriptHost {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            draws: 0,
            events: VecDeque::new(),
            grants: BTreeMap::new(),
            admission: Admission::accepted(),
            automatic_time: true,
            observations: BTreeMap::new(),
        }
    }

    pub fn push_event(&mut self, event: Event) {
        self.events.push_back(event);
    }

    pub fn with_events(mut self, events: impl IntoIterator<Item = Event>) -> Self {
        self.events.extend(events);
        self
    }

    pub fn set_grant(&mut self, grant: Grant) {
        self.grants.insert(grant.alias.clone(), grant);
    }

    pub fn set_admission(&mut self, admission: Admission) {
        self.admission = admission;
    }

    pub fn push_observation(&mut self, kind: impl Into<String>, value: Value) {
        self.observations
            .entry(kind.into())
            .or_default()
            .push_back(value);
    }

    /// SplitMix64, used only for observations when no explicit value was scripted.
    fn random(&mut self) -> u64 {
        self.draws = self.draws.wrapping_add(1);
        let mut z = self
            .seed
            .wrapping_add(self.draws.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

impl Default for ScriptHost {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Host for ScriptHost {
    fn admit(&mut self, _input: &Value, _config: &Config) -> Result<Admission, Refusal> {
        Ok(self.admission)
    }

    fn grant(&mut self, request: &Request) -> Result<Grant, Refusal> {
        self.grants
            .get(&request.alias)
            .cloned()
            .filter(|grant| grant.in_force)
            .ok_or(Refusal::Revoked)
    }

    fn dispatch(&mut self, _request: &Request) -> Result<(), HostError> {
        Ok(())
    }

    fn next_event(&mut self, _now_ms: i64) -> Result<Option<Event>, HostError> {
        Ok(self.events.pop_front())
    }

    fn automatic_time(&self) -> bool {
        self.automatic_time
    }

    fn draw(&mut self, upper: u64) -> Result<u64, HostError> {
        if upper == 0 {
            return Ok(self.random());
        }
        // Rejection sampling avoids modulo bias. The zone is the largest multiple
        // of upper in the 2^64 draw space, represented without overflowing.
        let zone = u64::MAX - (u64::MAX % upper);
        loop {
            let draw = self.random();
            if draw < zone {
                return Ok(draw % upper);
            }
        }
    }

    fn observe(&mut self, kind: &str) -> Result<Value, HostError> {
        if let Some(value) = self
            .observations
            .get_mut(kind)
            .and_then(VecDeque::pop_front)
        {
            return Ok(value);
        }
        match kind {
            "time" => Ok(Value::Instant(
                i64::try_from(self.draw(0)? / 2).unwrap_or(i64::MAX),
            )),
            "random" => Ok(Value::Int(
                i64::try_from(self.draw(0)? >> 1).unwrap_or(i64::MAX),
            )),
            "uuid" => Ok(Value::Str(format_uuid(self.draw(0)?))),
            _ => Err(HostError::Adapter(kind.to_owned())),
        }
    }

    fn settle(&mut self, _request: &Request) -> Result<SettleAnswer, HostError> {
        Ok(SettleAnswer::Unknown)
    }
}

fn format_uuid(draw: u64) -> String {
    // RFC 4122 version and variant bits, rendered as lower-case hex.
    let mut bytes = draw.to_be_bytes();
    if let Some(byte) = bytes.get_mut(6) {
        *byte = (*byte & 0x0f) | 0x40;
    }
    if let Some(byte) = bytes.get_mut(8) {
        *byte = (*byte & 0x3f) | 0x80;
    }
    let hex = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let mut out = String::with_capacity(36);
    for (index, ch) in hex.chars().enumerate() {
        if matches!(index, 8 | 13 | 18 | 23) {
            out.push('-');
        }
        out.push(ch);
    }
    out
}

/// Convert an outcome to its built-in ordinary problem.
#[must_use]
pub(super) fn outcome_problem(outcome: &Outcome) -> Option<Problem> {
    match outcome {
        Outcome::Ok(_) | Outcome::Pending => None,
        Outcome::Error(problem) => Some(problem.clone()),
        Outcome::Timeout => Some(Problem::new("Timeout")),
        Outcome::HbTimeout => Some(Problem::new("HbTimeout")),
        Outcome::Socket => Some(Problem::new("Socket")),
    }
}
