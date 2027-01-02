//! Canonical verbs shared by argument dispatch, diagnostics and agent discovery.
macro_rules! verbs {
    ($first:ident => $label:literal, $($variant:ident => $name:literal),+ $(,)?) => {
        #[derive(Clone, Copy)]
        pub(crate) enum Verb { $first, $($variant),+ }
        pub(crate) const VALID_COMMANDS: &str = concat!($label, $(", ", $name),+);
        impl Verb {
            pub(crate) fn entries() -> impl Iterator<Item = (Self, &'static str)> {
                [Self::$first, $(Self::$variant),+].into_iter().zip(VALID_COMMANDS.split(", "))
            }
        }
    };
}

verbs! {
    Help => "help",
    Version => "version",
    AgentContext => "agent-context",
    AiContext => "ai-context",
    Status => "status",
    System => "system",
    Action => "action",
    Validate => "validate",
    Verify => "verify",
    Explain => "explain",
    Compile => "compile",
    Run => "run",
    RunCompiled => "run-compiled",
    IpcServe => "ipc-serve",
    Inspect => "inspect",
    Events => "events",
    Replay => "replay",
    Trace => "trace",
    Retry => "retry",
    Resume => "resume",
    BenchRun => "bench-run",
    Doctor => "doctor",
    InspectPendingAsk => "inspect-pending-ask",
    ListSetAside => "list-set-aside",
    CommandOutcome => "command-outcome",
    EventsWithStats => "events-with-stats",
    Answer => "answer",
    Graph => "graph",
    Diff => "diff",
    Incident => "incident",
    Submit => "submit",
    Simulate => "simulate",
    Cancel => "cancel",
    Kill => "kill",
    RunFlow => "run-flow",
}
