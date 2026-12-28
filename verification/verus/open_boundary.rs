#[path = "../../crates/vb_runtime/src/shard/boundary_kernel.rs"]
mod boundary_kernel;

use boundary_kernel::{Awaited, Pause, TimedStep, TimerUse};
use vstd::prelude::*;

verus! {

pub enum Ending { Answer(u16), Timeout(u16) }

/// One question that the run asks at `asked` and then leaves for `next`. Answers
/// and timeouts arrive in any order and any number. At most one of them ends the
/// question, and it names the question that was asked.
fn settle(endings: &[Ending], asked: u16, next: u16, may_time_out: bool) -> (out: Option<usize>)
    requires asked != next,
    ensures out matches Some(i) ==> i < endings@.len() && (match endings@[i as int] {
        Ending::Answer(step) => step == asked,
        Ending::Timeout(step) => step == asked && may_time_out,
    }),
{
    let mut standing = asked;
    let mut pause = Pause::Asking;
    let mut settled: Option<usize> = None;
    let mut i: usize = 0;
    while i < endings.len()
        invariant
            i <= endings@.len(), asked != next,
            settled is None ==> standing == asked && pause is Asking,
            settled matches Some(k) ==> standing == next && pause is Other && k < i
                && (match endings@[k as int] {
                    Ending::Answer(step) => step == asked,
                    Ending::Timeout(step) => step == asked && may_time_out,
                }),
        decreases endings@.len() - i,
    {
        let ends = match &endings[i] {
            Ending::Answer(step) => boundary_kernel::ask_is_open(asked, standing, *step, pause),
            Ending::Timeout(step) => *step == asked && boundary_kernel::timer_may_fire(
                TimerUse::Ask, TimedStep::Ask { may_time_out }, *step, standing, pause),
        };
        if ends {
            assert(settled is None);
            settled = Some(i);
            standing = next;
            pause = Pause::Other;
        }
        i += 1;
    }
    settled
}

/// A question that may time out is only open while its own timer can end it.
fn no_question_waits_forever(armed: Option<(u16, TimerUse)>, asked: u16) -> (out: bool)
    ensures out ==> armed == Some((asked, TimerUse::Ask)),
{
    boundary_kernel::ask_timer_fits(true, armed, asked)
        && boundary_kernel::timer_may_fire(
            TimerUse::Ask, TimedStep::Ask { may_time_out: true }, asked, asked, Pause::Asking)
}

/// A due wait is always resolved, and in one way only: the run goes on, or it
/// ends because nothing follows.
fn a_due_wait_is_resolved(followed: bool, named: u16, standing: u16, pause: Pause) -> (out: (bool, bool))
    ensures out.0 == followed, out.1 == !followed,
{
    let step = TimedStep::Wait { followed };
    (
        boundary_kernel::timer_may_fire(TimerUse::Wait, step, named, standing, pause),
        boundary_kernel::timer_ends_run(TimerUse::Wait, step),
    )
}

/// A run that rests on a question with exactly the timer the question needs can
/// be answered, so the arming and the answering side never disagree.
fn an_asked_question_can_be_answered(asked: u16, may_time_out: bool) -> (out: bool)
    ensures out,
{
    let armed = if boundary_kernel::needs_timer(Awaited::Answer { may_time_out }) {
        Some((asked, TimerUse::Ask))
    } else {
        None
    };
    boundary_kernel::ask_is_open(asked, asked, asked, Pause::Asking)
        && boundary_kernel::ask_timer_fits(may_time_out, armed, asked)
}

/// The row that resolves a delayed retry is written for the timer that may fire
/// on the waiting step, and for no other timer and no other step.
fn a_retry_wait_ends_once(armed: Option<(u16, TimerUse)>, standing: u16, step: TimedStep) -> (out: bool)
    ensures out ==> armed == Some((standing, TimerUse::Wait))
        && step == (TimedStep::Action { delays_retry: true }),
{
    let resolved = boundary_kernel::resolves_retry(armed, standing, step);
    if resolved {
        let fires = boundary_kernel::timer_may_fire(TimerUse::Wait, step, standing, standing, Pause::Waiting);
        assert(fires);
    }
    resolved
}

/// A retry timer never starts an action that already runs or is done.
fn retry(named: u16, standing: u16, pause: Pause) -> (out: bool)
    ensures out ==> named == standing && pause is Waiting,
{
    boundary_kernel::timer_may_fire(
        TimerUse::Wait, TimedStep::Action { delays_retry: true }, named, standing, pause)
}

}
