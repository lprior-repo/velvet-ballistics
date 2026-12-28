#[path = "../../crates/vb_runtime/src/shard/helpers/gate_pause.rs"]
mod gate_pause;

use gate_pause::{Boundary, Guard, Pending, Restore, Standing};
use vstd::prelude::*;

verus! {

pub enum Event {
    /// The run is driven to an action of this number.
    Schedule(u16),
    /// The run is driven to a wait or a question.
    Wait,
    /// A plain gate, or a bound one for an action.
    OpenPlain,
    OpenBound(u16),
    /// The process stops here and the run is recovered from its rows.
    Crash,
}

/// One run that is stopped by gates, for any order of requests, until it goes
/// on again. Every state that the live rules allow is restored after a crash at
/// any row, and a run never has a gate beside a wait or an answer. Row numbers
/// grow by one with every row.
fn hold(events: &[Event], first: u64, attempt: u16) -> (restored: bool)
    requires first + events@.len() < u64::MAX,
    ensures restored,
{
    let mut standing = Standing::Ready;
    let mut action: Option<(u16, u64)> = None;
    let mut waits = false;
    let mut plain = false;
    let mut bound = false;
    let mut all_guard = true;
    let mut row = first;
    let mut restored = true;
    let mut i: usize = 0;
    while i < events.len()
        invariant
            i <= events@.len(), first + events@.len() < u64::MAX, row <= first + i, restored,
            !(plain && bound), all_guard,
            action matches Some(a) ==> a.1 < row && !plain && !waits && standing is Resting,
            waits ==> !plain && !bound && standing is Resting,
            plain || bound ==> !waits && standing is Resting,
            standing is Ready ==> action is None && !waits && !plain && !bound,
        decreases events@.len() - i,
    {
        match &events[i] {
            Event::Schedule(number) => {
                if let Standing::Ready = standing {
                    action = Some((*number, row));
                    standing = Standing::Resting;
                    row += 1;
                }
            },
            Event::Wait => {
                if let Standing::Ready = standing {
                    waits = true;
                    standing = Standing::Resting;
                    row += 1;
                }
            },
            Event::OpenPlain => {
                let pending = if action.is_some() { Pending::OtherAction } else { Pending::Nothing };
                if gate_pause::may_open(false, standing, pending, waits, false) {
                    plain = true;
                    standing = Standing::Resting;
                    row += 1;
                }
            },
            Event::OpenBound(guarded) => {
                let pending = match action {
                    None => Pending::Nothing,
                    Some((number, _)) if number == *guarded => Pending::ThisAction,
                    Some(_) => Pending::OtherAction,
                };
                if gate_pause::may_open(true, standing, pending, waits, false) {
                    if let Some((number, scheduled_at)) = action {
                        all_guard = all_guard && gate_pause::guards(Guard {
                            opened_at: row, scheduled_at, same_run: true,
                            same_action: number == *guarded, attempt, run_attempt: attempt,
                        });
                    }
                    bound = true;
                    standing = Standing::Resting;
                    row += 1;
                }
            },
            Event::Crash => {
                let boundary = if action.is_some() {
                    Boundary::Action
                } else if waits {
                    Boundary::TimeOrAnswer
                } else {
                    Boundary::Nothing
                };
                if plain || bound {
                    restored = matches!(
                        gate_pause::may_restore(boundary, plain, bound, all_guard), Restore::Allowed);
                }
            },
        }
        i += 1;
    }
    restored
}

/// A gate that was opened for an earlier action, or an earlier attempt of the
/// run, never stands for the action that the run waits for now.
fn an_old_gate_guards_nothing(guard: Guard) -> (out: bool)
    requires guard.opened_at < guard.scheduled_at || guard.attempt < guard.run_attempt,
    ensures !out,
{
    gate_pause::guards(guard)
}

}
