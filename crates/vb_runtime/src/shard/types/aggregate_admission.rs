use super::RuntimeState;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Rejected {
    Failed,
    Terminal,
    Missing,
}

// Delay map lookups until higher-priority rejections have been ruled out.
pub(super) fn runtime_write(
    state: RuntimeState,
    terminal: impl FnOnce() -> bool,
    member: impl FnOnce() -> bool,
) -> Result<(), Rejected> {
    if state == RuntimeState::Failed {
        return Err(Rejected::Failed);
    }
    if terminal() {
        return Err(Rejected::Terminal);
    }
    if !member() {
        return Err(Rejected::Missing);
    }
    Ok(())
}

pub(super) fn boundary_live(terminal: bool, member: impl FnOnce() -> bool) -> bool {
    !terminal && member()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_overrides_stale_membership_before_lookup() {
        let mut queried = false;
        let mut stale = || {
            queried = true;
            true
        };
        assert!(!boundary_live(true, &mut stale));
        assert_eq!(
            runtime_write(RuntimeState::Running, || true, &mut stale),
            Err(Rejected::Terminal)
        );
        assert_eq!(
            runtime_write(RuntimeState::Failed, || true, &mut stale),
            Err(Rejected::Failed)
        );
        assert!(!queried);
    }

    #[test]
    fn active_and_missing_runs_are_distinct() {
        assert!(boundary_live(false, || true));
        assert!(!boundary_live(false, || false));
        assert_eq!(
            runtime_write(RuntimeState::Running, || false, || true),
            Ok(())
        );
        assert_eq!(
            runtime_write(RuntimeState::Running, || false, || false),
            Err(Rejected::Missing)
        );
        assert_eq!(
            runtime_write(RuntimeState::Failed, || false, || true),
            Err(Rejected::Failed)
        );
    }
}

#[cfg(kani)]
#[kani::proof]
fn kani_terminal_pending_admission() {
    let terminal: bool = kani::any();
    let tracked: bool = kani::any();
    let checked_out: bool = kani::any();
    let live = boundary_live(terminal, || tracked || checked_out);
    if terminal {
        assert!(!live);
    } else {
        assert_eq!(live, tracked || checked_out);
    }
}

#[cfg(kani)]
#[kani::proof]
fn kani_terminal_runtime_admission() {
    let state = match kani::any::<u8>() {
        0 => RuntimeState::Initial,
        1 => RuntimeState::Running,
        2 => RuntimeState::Resumable,
        3 => RuntimeState::Resuming,
        _ => RuntimeState::Failed,
    };
    let failed = matches!(state, RuntimeState::Failed);
    let terminal: bool = kani::any();
    let member: bool = kani::any();
    let result = runtime_write(state, || terminal, || member);
    match (failed, terminal, member) {
        (true, _, _) => assert_eq!(result, Err(Rejected::Failed)),
        (false, true, _) => assert_eq!(result, Err(Rejected::Terminal)),
        (false, false, false) => assert_eq!(result, Err(Rejected::Missing)),
        (false, false, true) => assert_eq!(result, Ok(())),
    }
}
