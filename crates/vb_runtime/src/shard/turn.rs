#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Ticks in a row that a due timer or a ready run gives way before it is served.
pub(crate) const PATIENCE: u8 = 8;

/// The kinds of work one shard tick can serve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum WorkClass {
    Command,
    Timer,
    Run,
}

/// Whether each kind of work is waiting when a tick starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct Waiting {
    pub(crate) command: bool,
    pub(crate) timer: bool,
    pub(crate) run: bool,
}

/// How many ticks in a row waiting timers and runs have given way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct Passed {
    pub(crate) timer: u8,
    pub(crate) run: u8,
}

/// The class this tick serves. Commands go before due timers and due timers before
/// ready runs, until a waiting timer or run has given way `patience` times.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == if waiting.run && passed.run >= patience { Some(WorkClass::Run) }
        else if waiting.timer && passed.timer >= patience { Some(WorkClass::Timer) }
        else if waiting.command { Some(WorkClass::Command) }
        else if waiting.timer { Some(WorkClass::Timer) }
        else if waiting.run { Some(WorkClass::Run) }
        else { None },
))]
pub(crate) const fn next_class(
    passed: Passed,
    waiting: Waiting,
    patience: u8,
) -> Option<WorkClass> {
    if waiting.run && passed.run >= patience {
        Some(WorkClass::Run)
    } else if waiting.timer && passed.timer >= patience {
        Some(WorkClass::Timer)
    } else if waiting.command {
        Some(WorkClass::Command)
    } else if waiting.timer {
        Some(WorkClass::Timer)
    } else if waiting.run {
        Some(WorkClass::Run)
    } else {
        None
    }
}

/// Work that waited and was not served has given way once more.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.timer == if !waiting.timer || served == Some(WorkClass::Timer) { 0u8 }
        else if passed.timer == u8::MAX { u8::MAX } else { (passed.timer + 1) as u8 },
    out.run == if !waiting.run || served == Some(WorkClass::Run) { 0u8 }
        else if passed.run == u8::MAX { u8::MAX } else { (passed.run + 1) as u8 },
))]
pub(crate) const fn passed_after(
    passed: Passed,
    waiting: Waiting,
    served: Option<WorkClass>,
) -> Passed {
    let timer = if !waiting.timer || matches!(served, Some(WorkClass::Timer)) {
        0
    } else {
        passed.timer.saturating_add(1)
    };
    let run = if !waiting.run || matches!(served, Some(WorkClass::Run)) {
        0
    } else {
        passed.run.saturating_add(1)
    };
    Passed { timer, run }
}
