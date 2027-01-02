//! Runtime values shared by the interpreter and host adapters.
use crate::value::Value;
use std::collections::BTreeMap;

/// The fixed identity fields of one deployment and run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub tenant: String,
    pub deployment: String,
    pub run: String,
    pub origin: String,
    pub redrives: u64,
}

impl Identity {
    #[must_use]
    pub fn new(run: impl Into<String>) -> Self {
        let run = run.into();
        Self {
            tenant: "simulator".to_owned(),
            deployment: "simulator".to_owned(),
            origin: run.clone(),
            run,
            redrives: 0,
        }
    }
}

/// Admission configuration, separate from the trusted host contract.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub identity: Identity,
    pub flow_name: String,
    /// Accepted start in integer milliseconds.
    pub start_ms: i64,
    /// Root `to`, in milliseconds.
    pub deadline_ms: u64,
    /// Maximum abstract work charged by expression evaluation.
    pub work_limit: u64,
    /// Maximum logical bytes of the root input and result.
    pub max_bytes: u64,
    /// Maximum history records. Zero disables the limit.
    pub history_limit: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            identity: Identity::new("run"),
            flow_name: "flow".to_owned(),
            start_ms: 0,
            deadline_ms: 60_000,
            work_limit: u64::MAX,
            max_bytes: u64::MAX,
            history_limit: 0,
        }
    }
}

/// Why a run was not accepted. No history or effect is produced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Input,
    Approval,
    Revoked,
    Capacity,
    Redrive,
}

impl Refusal {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Input => "E_INPUT",
            Self::Approval => "E_APPROVAL",
            Self::Revoked => "E_REVOKED",
            Self::Capacity => "E_CAPACITY",
            Self::Redrive => "E_REDRIVE",
        }
    }
}

/// Admission decision supplied by the trusted host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Admission {
    pub approved: bool,
    pub grant_in_force: bool,
    pub capacity: bool,
}

impl Admission {
    #[must_use]
    pub const fn accepted() -> Self {
        Self {
            approved: true,
            grant_in_force: true,
            capacity: true,
        }
    }

    pub fn refusal(self) -> Option<Refusal> {
        if !self.approved {
            Some(Refusal::Approval)
        } else if !self.grant_in_force {
            Some(Refusal::Revoked)
        } else if !self.capacity {
            Some(Refusal::Capacity)
        } else {
            None
        }
    }
}

/// A hard fault. These never enter retry or handler matching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    RunTimeout,
    Cancelled,
    Revoked,
    BudgetSpent,
    Indeterminate,
    Diverged,
    AssertFailed,
}

impl Fault {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::RunTimeout => "RunTimeout",
            Self::Cancelled => "Cancelled",
            Self::Revoked => "Revoked",
            Self::BudgetSpent => "BudgetSpent",
            Self::Indeterminate => "Indeterminate",
            Self::Diverged => "Diverged",
            Self::AssertFailed => "AssertFailed",
        }
    }
}

/// An ordinary `#problem` value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub code: String,
    pub origin: String,
    pub cause: String,
    pub class: String,
}

impl Problem {
    #[must_use]
    pub fn new(code: impl Into<String>) -> Self {
        let code = code.into();
        Self {
            origin: code.clone(),
            code,
            cause: String::new(),
            class: "ordinary".to_owned(),
        }
    }

    #[must_use]
    pub fn with_cause(mut self, cause: impl Into<String>) -> Self {
        self.cause = public_cause(&cause.into());
        self
    }

    #[must_use]
    pub fn with_origin(mut self, origin: impl Into<String>) -> Self {
        self.origin = origin.into();
        self
    }

    /// Convert to the record shape used by expressions as `err`.
    #[must_use]
    pub fn value(&self) -> Value {
        let mut fields = BTreeMap::new();
        fields.insert("code".to_owned(), Value::Str(self.code.clone()));
        fields.insert("origin".to_owned(), Value::Str(self.origin.clone()));
        fields.insert("cause".to_owned(), Value::Str(self.cause.clone()));
        fields.insert("class".to_owned(), Value::Str(self.class.clone()));
        Value::Record(fields)
    }
}

/// Cut public text after the last whole character within 256 bytes.
#[must_use]
pub(super) fn public_cause(text: &str) -> String {
    if text.len() <= 256 {
        return text.to_owned();
    }
    let mut end = 256;
    while !text.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    text.get(..end).unwrap_or("").to_owned()
}

/// One final run status.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Running,
    Succeeded(Value),
    Failed(Problem),
    Cancelled,
    Faulted(Fault),
}

/// Result returned when no outside observation is currently available.
#[derive(Clone, Debug, PartialEq)]
pub struct RunResult {
    pub status: Status,
    pub history: History,
}

/// The part of an effect identity that is stable across retries and redrives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestIdentity {
    pub path: String,
    pub state: String,
    pub role: Role,
    pub operation: EffectKind,
    pub ordinal: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Source,
    Sink,
    Unit,
    Main,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectKind {
    Task,
    Http,
    Call,
    Reader,
    Writer,
    Ask,
    Event,
    Report,
}

impl EffectKind {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Http => "http",
            Self::Call => "call",
            Self::Reader => "reader",
            Self::Writer => "writer",
            Self::Ask => "ask",
            Self::Event => "event",
            Self::Report => "report",
        }
    }
}

/// A frozen effect request. `key` excludes the attempt number.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub identity: RequestIdentity,
    /// Contract alias whose grant authorizes this request.
    pub alias: String,
    pub attempt: u64,
    pub deadline_ms: i64,
    pub key: Vec<u8>,
    pub args: Value,
    pub args_bytes: Vec<u8>,
    pub mutates: bool,
    pub deduplicates: bool,
}

/// A successful result or an ordinary error from an adapter.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Ok(Value),
    Error(Problem),
    Timeout,
    HbTimeout,
    Socket,
    /// No final response yet. The attempt remains open.
    Pending,
}

/// Why execution is suspended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingKind {
    Effect,
    Wait,
    Answer,
    ExternalEvent,
    Retry,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub kind: PendingKind,
    pub path: String,
    pub state: String,
    pub wake_ms: i64,
    pub attempt: u64,
}

/// One external observation. Hosts return these in recorded arrival order.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Advance(i64),
    /// A raw clock reading. Recorded time never moves backwards.
    Clock(i64),
    Cancel,
    Revoke,
    Crash,
    Resume,
    Reply {
        path: String,
        attempt: u64,
        outcome: Outcome,
        duplicate: bool,
    },
    Answer {
        path: String,
        value: Value,
        authenticated: bool,
        role: bool,
        grant: bool,
        at_ms: i64,
    },
    ExternalEvent {
        path: String,
        key: Value,
        value: Value,
        at_ms: i64,
    },
    Settle {
        path: String,
        answer: SettleAnswer,
    },
    Redrive,
    Fault(Fault),
    Observe(Value),
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettleAnswer {
    Final(Outcome),
    NoEffect,
    Pending,
    Unknown,
}

/// A value supplied once by an outside observation and then replayed.
#[derive(Clone, Debug, PartialEq)]
pub enum Observation {
    Outcome(Outcome),
    Answer(Value),
    External(Value),
    Observed(Value),
    Wake,
    Retry(u64),
    Settle(SettleAnswer),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateEnding {
    Entered,
    Ok,
    Error,
    Failed,
    Succeeded,
    Cancelled,
    Faulted,
    Suspended,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateRecord {
    pub path: String,
    pub state: String,
    pub kind: String,
    pub ending: StateEnding,
    pub at_ms: i64,
}

/// Append-only deterministic history. Sensitive-value encryption belongs to the
/// production store; this reference history is for public simulation fixtures.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    pub records: Vec<Record>,
    pub states: Vec<StateRecord>,
    pub requests: Vec<Request>,
    pub observations: Vec<Observation>,
    pub now_ms: i64,
    pub work: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Record {
    Start(Config),
    Intent(Request),
    Outcome {
        path: String,
        attempt: u64,
        outcome: Outcome,
    },
    Timer {
        path: String,
        wake_ms: i64,
    },
    Handler {
        path: String,
        error: Problem,
        target: String,
    },
    Unresolved(Request),
    Settled {
        path: String,
        answer: SettleAnswer,
    },
    Terminal(Status),
}
