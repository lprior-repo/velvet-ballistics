#![forbid(unsafe_code)]
use crate::SourceMark;
use crate::expression::ParsedExpression;
use vb_core::{ActionId, SlotIdx, StepIdx};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowAst {
    pub version: Box<str>,
    pub name: Box<str>,
    pub trigger: TriggerAst,
    pub inputs: Vec<AstMapEntry<AstValue>>,
    pub vars: Vec<AstMapEntry<AstValue>>,
    pub secrets: Vec<AstMapEntry<Box<str>>>,
    pub result: Vec<AstMapEntry<AstExpression>>,
    pub examples: Vec<AstValue>,
    pub steps: Vec<StepAst>,
    pub mark: Option<SourceMark>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AstMapEntry<T> {
    pub name: Box<str>,
    pub value: T,
    pub mark: Option<SourceMark>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TriggerAst {
    Manual {
        mark: Option<SourceMark>,
    },
    Webhook {
        path: Option<Box<str>>,
        method: Option<Box<str>>,
        unique: Option<Box<str>>,
        mark: Option<SourceMark>,
    },
    Schedule {
        cron: Box<str>,
        timezone: Option<Box<str>>,
        mark: Option<SourceMark>,
    },
    Event {
        name: Box<str>,
        mark: Option<SourceMark>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepAst {
    pub id: Box<str>,
    pub name: Option<Box<str>>,
    pub primitive: StepPrimitiveAst,
    pub kind: StepKindAst,
    pub mark: Option<SourceMark>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StepPrimitiveAst {
    Set,
    Run,
    Do,
    Save,
    Choose,
    ForEach,
    Together,
    Collect,
    Reduce,
    Repeat,
    Wait,
    Ask,
    Finish,
}

/// Numeric source operands are values. Only constructed ASTs can read slots here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepInputAst {
    Integer(i64),
    Slot(SlotIdx),
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum StepKindAst {
    Run {
        action: ActionId,
        input: StepInputAst,
    },
    Save {
        fields: Vec<AstMapEntry<AstValue>>,
    },
    Choose {
        condition: AstExpression,
        on_true: StepIdx,
        on_false: StepIdx,
    },
    ForEach {
        input: StepInputAst,
        item: SlotIdx,
        limit: u32,
    },
    Together {
        branches: Vec<StepIdx>,
    },
    Collect {
        source: StepInputAst,
        limit: u32,
        page_size: u32,
    },
    Reduce {
        input: StepInputAst,
        accumulator: SlotIdx,
        initial: AstValue,
    },
    Repeat {
        max_attempts: u16,
    },
    Wait {
        slot: StepInputAst,
        timeout: Option<StepInputAst>,
        is_event: bool,
    },
    Ask {
        prompt: StepInputAst,
        answer: SlotIdx,
        timeout: Option<StepInputAst>,
    },
    Finish {
        result: AstExpression,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AstValue {
    Null,
    Bool(bool),
    I64(i64),
    Text(Box<str>),
    Reference(Box<str>),
    Sequence(Vec<AstValue>),
    Mapping(Vec<AstMapEntry<AstValue>>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AstExpression {
    Slot(SlotIdx),
    Reference(Box<str>),
    Parsed(Box<ParsedExpression>),
    Literal(AstValue),
}
