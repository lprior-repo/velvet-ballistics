use super::Failure;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Suite {
    IrGenerated,
    Replay,
    ApiIpc,
    YamlEvents,
    StrictSimulated,
}

const SUITES: &[Suite] = &[
    Suite::IrGenerated,
    Suite::Replay,
    Suite::ApiIpc,
    Suite::YamlEvents,
    Suite::StrictSimulated,
];

impl Suite {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::IrGenerated => "ir-generated",
            Self::Replay => "replay",
            Self::ApiIpc => "api-ipc",
            Self::YamlEvents => "yaml-events",
            Self::StrictSimulated => "strict-simulated",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Workflow {
    Minimal,
    IssueTriage,
}

const WORKFLOWS: &[Workflow] = &[Workflow::Minimal, Workflow::IssueTriage];

impl Workflow {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Minimal => "minimal",
            Self::IssueTriage => "issue_triage",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CrashPoint {
    ActionDispatch,
    ActionScheduled,
    ActionCompletedBeforeSlotWrite,
}

const CRASH_POINTS: &[CrashPoint] = &[
    CrashPoint::ActionDispatch,
    CrashPoint::ActionScheduled,
    CrashPoint::ActionCompletedBeforeSlotWrite,
];

impl CrashPoint {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::ActionDispatch => "action_dispatch",
            Self::ActionScheduled => "ActionScheduled",
            Self::ActionCompletedBeforeSlotWrite => "ActionCompletedBeforeSlotWrite",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CrashSelection {
    At(CrashPoint),
    All,
}

impl CrashSelection {
    pub(crate) fn admits(self, point: CrashPoint) -> bool {
        match self {
            Self::All => true,
            Self::At(selected) => selected == point,
        }
    }
}

pub(crate) enum Command {
    DiffTest(Suite),
    ReplayLab,
    CrashLab {
        workflow: Workflow,
        selection: CrashSelection,
    },
}

fn find<T: Copy>(all: &[T], text: &str, name: fn(T) -> &'static str) -> Option<T> {
    all.iter().copied().find(|item| name(*item) == text)
}

fn usage(detail: &str) -> Failure {
    Failure::Usage(format!("{detail}; {}", super::USAGE))
}

fn crash_point(text: &str) -> Result<CrashPoint, Failure> {
    find(CRASH_POINTS, text, CrashPoint::name)
        .ok_or_else(|| usage(&format!("unknown crash point `{text}`")))
}

pub(crate) fn parse(argv: &[String]) -> Result<Command, Failure> {
    match argv {
        [cmd, flag, value] if cmd == "diff-test" && flag == "--suite" => {
            find(SUITES, value, Suite::name)
                .map(Command::DiffTest)
                .ok_or_else(|| usage(&format!("unknown suite `{value}`")))
        }
        [cmd] if cmd == "replay-lab" => Ok(Command::ReplayLab),
        [cmd, rest @ ..] if cmd == "crash-lab" => parse_crash(rest),
        _ => Err(usage("unrecognized arguments")),
    }
}

fn parse_crash(rest: &[String]) -> Result<Command, Failure> {
    let (workflow_text, selection) = match rest {
        [flag, workflow, at, point] if flag == "--workflow" && at == "--crash-at" => {
            (workflow.as_str(), CrashSelection::At(crash_point(point)?))
        }
        [flag, workflow, all] if flag == "--workflow" && all == "--all-crash-points" => {
            (workflow.as_str(), CrashSelection::All)
        }
        _ => {
            return Err(usage(
                "crash-lab expects --workflow <name> with --crash-at <point> or --all-crash-points",
            ));
        }
    };
    let workflow = find(WORKFLOWS, workflow_text, Workflow::name)
        .ok_or_else(|| usage(&format!("unknown workflow `{workflow_text}`")))?;
    Ok(Command::CrashLab {
        workflow,
        selection,
    })
}
