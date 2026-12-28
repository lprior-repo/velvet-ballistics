#![forbid(unsafe_code)]

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TriggerAst {
    Manual,
    Schedule { cron: String },
    Event { event_type: String },
    Webhook,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AuthorValue {
    Null,
    Bool(bool),
    I64(i64),
    Text(String),
    Sequence(Vec<AuthorValue>),
    Mapping(Vec<AuthorEntry<AuthorValue>>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorEntry<T> {
    pub key: String,
    pub value: T,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepAst {
    pub id: String,
    pub name: Option<String>,
    pub condition: Option<String>,
    pub primitive: StepPrimitive,
    pub with: Option<AuthorValue>,
    pub retry: Option<RetryPolicy>,
    pub on_error: Option<ErrorHandlerAst>,
    pub then: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum StepPrimitive {
    Set {
        output: String,
        value: String,
    },
    Save {
        value: ScalarValue,
    },
    Do {
        action: String,
        input: String,
    },
    Choose {
        branches: Vec<ChooseBranch>,
        otherwise: Option<String>,
    },
    ForEach {
        variable: String,
        input: String,
        at_once: Option<u32>,
        body: Vec<StepAst>,
    },
    Together {
        branches: Vec<TogetherBranch>,
    },
    Collect {
        variable: String,
        source: String,
        pages: Option<u32>,
        items: Option<u32>,
        body: Vec<StepAst>,
    },
    Aggregate {
        variable: String,
        input: String,
        each: Option<String>,
        initial: String,
        body: Vec<StepAst>,
    },
    Repeat {
        max_attempts: u16,
        body: Vec<StepAst>,
    },
    Wait {
        event: Option<String>,
        timeout: Option<String>,
    },
    Ask {
        prompt: String,
        timeout: Option<String>,
    },
    Finish {
        result: ScalarValue,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScalarValue {
    String(String),
    Integer(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChooseBranch {
    pub when: String,
    pub steps: Vec<StepAst>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TogetherBranch {
    pub label: String,
    pub steps: Vec<StepAst>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryPolicy {
    pub max_attempts: u16,
    pub delay: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorHandlerAst {
    pub handler: String,
}
