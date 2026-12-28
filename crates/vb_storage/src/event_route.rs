#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum LegacyEventCategory {
    Run,
    Step,
    Action,
    Wait,
}

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum JournalRecordCategory {
    Run,
    Step,
    Action,
    WaitAsk,
    Policy,
    Compat,
    Continuation,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is Run) == run,
    (out is Step) == (!run && step),
    (out is Action) == (!run && !step && action),
    (out is Wait) == (!run && !step && !action),
))]
pub(crate) const fn legacy_route(run: bool, step: bool, action: bool) -> LegacyEventCategory {
    if run {
        LegacyEventCategory::Run
    } else if step {
        LegacyEventCategory::Step
    } else if action {
        LegacyEventCategory::Action
    } else {
        LegacyEventCategory::Wait
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Some(JournalRecordCategory::Continuation)) == carrier,
    (out == Some(JournalRecordCategory::Run)) == (!carrier && run),
    (out == Some(JournalRecordCategory::Step)) == (!carrier && !run && step),
    (out == Some(JournalRecordCategory::Action)) == (!carrier && !run && !step && action),
    (out == Some(JournalRecordCategory::WaitAsk)) == (!carrier && !run && !step && !action && wait),
    (out == Some(JournalRecordCategory::Policy)) == (!carrier && !run && !step && !action && !wait && policy),
    (out == Some(JournalRecordCategory::Compat)) == (!carrier && !run && !step && !action && !wait && !policy && compat),
    (out is None) == !(carrier || run || step || action || wait || policy || compat),
))]
pub(crate) const fn route(
    carrier: bool,
    run: bool,
    step: bool,
    action: bool,
    wait: bool,
    policy: bool,
    compat: bool,
) -> Option<JournalRecordCategory> {
    use JournalRecordCategory as Kind;
    if carrier {
        return Some(Kind::Continuation);
    }
    match legacy_route(run, step, action) {
        LegacyEventCategory::Run => Some(Kind::Run),
        LegacyEventCategory::Step => Some(Kind::Step),
        LegacyEventCategory::Action => Some(Kind::Action),
        LegacyEventCategory::Wait if wait => Some(Kind::WaitAsk),
        LegacyEventCategory::Wait if policy => Some(Kind::Policy),
        LegacyEventCategory::Wait if compat => Some(Kind::Compat),
        LegacyEventCategory::Wait => None,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (!metadata && !deadline && !tenant && !carrier),
))]
pub(crate) const fn affects_state(
    metadata: bool,
    deadline: bool,
    tenant: bool,
    carrier: bool,
) -> bool {
    !(metadata || deadline || tenant || carrier)
}
