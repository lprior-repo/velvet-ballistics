#[path = "../../crates/vb_runtime/src/shard/boundary_kernel.rs"]
mod boundary_kernel;

use boundary_kernel::{Pause, TimedStep, TimerUse};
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

/// A retry timer never starts an action that already runs or is done.
fn retry(named: u16, standing: u16, pause: Pause) -> (out: bool)
    ensures out ==> named == standing && pause is Waiting,
{
    boundary_kernel::timer_may_fire(
        TimerUse::Wait, TimedStep::Action { delays_retry: true }, named, standing, pause)
}

}
