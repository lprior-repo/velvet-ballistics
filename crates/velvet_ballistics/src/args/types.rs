#![forbid(unsafe_code)]

use std::path::PathBuf;

use crate::commands_journal::TraceFilters;

mod options;

pub(crate) use crate::command_registry::VALID_COMMANDS;
pub(crate) use options::{
    ActionRegistryMode, DurabilityMode, EmitTarget, EventStatus, OutputFormat, StatusOptions,
    StepTarget, SystemStatusOptions, VerifyProfile,
};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Help {
        command: Option<String>,
    },
    Version,
    AgentContext {
        deliver: Option<String>,
    },
    AiContext {
        run_id: String,
        db: PathBuf,
        output: OutputFormat,
    },
    Status {
        options: StatusOptions,
        output: OutputFormat,
    },
    SystemStatus {
        options: SystemStatusOptions,
        output: OutputFormat,
    },
    ActionList {
        output: OutputFormat,
        registry: ActionRegistryMode,
    },
    ActionInspect {
        action_name: String,
        output: OutputFormat,
        registry: ActionRegistryMode,
    },
    Verify {
        workflow: PathBuf,
        profile: VerifyProfile,
        output: OutputFormat,
    },
    Validate {
        workflow: PathBuf,
        output: OutputFormat,
    },
    Compile {
        workflow: PathBuf,
        emit: EmitTarget,
        out: PathBuf,
        output: OutputFormat,
    },
    Run {
        workflow: PathBuf,
        input_bin: PathBuf,
        durability: DurabilityMode,
        db: Option<PathBuf>,
        step: Option<StepTarget>,
        output: OutputFormat,
    },
    RunCompiled {
        workflow: PathBuf,
        input_bin: PathBuf,
        durability: DurabilityMode,
        db: Option<PathBuf>,
        output: OutputFormat,
    },
    RunFlow {
        workflow: PathBuf,
        contract: PathBuf,
        input: PathBuf,
        db: PathBuf,
        output: OutputFormat,
    },
    IpcServe {
        checkpoint: crate::checkpoint_config::CheckpointConfig,
        socket: PathBuf,
        db: PathBuf,
    },
    Inspect {
        run_id: String,
        db: PathBuf,
        output: OutputFormat,
    },
    Events {
        run_id: String,
        db: PathBuf,
        output: OutputFormat,
        status: Option<EventStatus>,
        limit: Option<i64>,
    },
    Replay {
        run_id: String,
        db: PathBuf,
        output: OutputFormat,
    },
    Trace {
        run_id: String,
        db: PathBuf,
        output: OutputFormat,
        filters: TraceFilters,
    },
    Retry {
        run_id: String,
        step: Option<u16>,
        db: PathBuf,
        output: OutputFormat,
        from_start: bool,
    },
    Resume {
        run_id: String,
        db: PathBuf,
        output: OutputFormat,
    },
    BenchRun {
        workflow: PathBuf,
        output: OutputFormat,
    },
    Doctor {
        db: Option<PathBuf>,
        output: OutputFormat,
    },
    Explain {
        workflow: PathBuf,
        output: OutputFormat,
    },
    InspectPendingAsk {
        run_id: String,
        db: PathBuf,
        socket: Option<PathBuf>,
        output: OutputFormat,
    },
    ListSetAside {
        from_run: String,
        limit: u32,
        db: PathBuf,
        output: OutputFormat,
    },
    QueryCommandOutcome {
        run_id: String,
        ticket: u64,
        db: PathBuf,
        output: OutputFormat,
    },
    EventsWithStats {
        run_id: String,
        from_sequence: u64,
        db: PathBuf,
        output: OutputFormat,
    },
    Answer {
        run_id: String,
        selector: super::AnswerSelector,
        value_file: PathBuf,
        db: PathBuf,
        socket: Option<PathBuf>,
        output: OutputFormat,
    },
    Graph {
        workflow: PathBuf,
        output: OutputFormat,
    },
    WorkflowDiff {
        workflow: PathBuf,
        against: Option<PathBuf>,
        db: Option<PathBuf>,
        output: OutputFormat,
    },
    Diff {
        run_a: String,
        run_b: String,
        db: PathBuf,
        output: OutputFormat,
    },
    Incident {
        run_id: String,
        db: PathBuf,
        output: OutputFormat,
    },
    Simulate {
        workflow: PathBuf,
        output: OutputFormat,
    },
    Submit {
        workflow: PathBuf,
        input_bin: PathBuf,
        db: PathBuf,
        durability: DurabilityMode,
        output: OutputFormat,
    },
    Cancel {
        run_id: String,
        db: PathBuf,
        socket: Option<PathBuf>,
        reason: Option<String>,
        output: OutputFormat,
    },
    Kill {
        run_id: String,
        db: PathBuf,
        output: OutputFormat,
    },
}
