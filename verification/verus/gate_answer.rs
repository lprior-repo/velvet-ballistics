#[path = "../../crates/vb_runtime/src/shard/helpers/gate_answer.rs"]
mod gate_answer;

use gate_answer::Found;
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub enum Word { Settle, HandTo(u64), AskMore }

#[derive(Clone, Copy)]
pub struct Answer {
    pub run: u64,
    pub by: u64,
    pub at_ms: u64,
    pub word: Word,
}

/// One gate of `owner` under any answers of any people, in any order. At most
/// one of them settles it. That one came from the run of the gate, not from the
/// future, and from the person whom the gate was handed to last.
fn decide(answers: &[Answer], owner: u64, clock_ms: u64) -> (out: Option<usize>)
    ensures out matches Some(i) ==> i < answers@.len() && answers@[i as int].run == owner
        && answers@[i as int].at_ms <= clock_ms && answers@[i as int].word is Settle,
{
    let mut open = Some(owner);
    let mut handed_to: Option<u64> = None;
    let mut settled: Option<usize> = None;
    let mut i: usize = 0;
    while i < answers.len()
        invariant
            i <= answers@.len(),
            settled is Some <==> open is None,
            open matches Some(run) ==> run == owner,
            settled matches Some(k) ==> k < i && answers@[k as int].run == owner
                && answers@[k as int].at_ms <= clock_ms && answers@[k as int].word is Settle,
        decreases answers@.len() - i,
    {
        let answer = answers[i];
        let is_delegate = match handed_to { Some(person) => Some(person == answer.by), None => None };
        if !gate_answer::from_future(answer.at_ms, clock_ms) && gate_answer::may_answer(is_delegate) {
            if let Found::Open = gate_answer::find(false, open, answer.run, true) {
                assert(handed_to matches Some(person) ==> person == answer.by);
                match answer.word {
                    Word::Settle => {
                        assert(settled is None);
                        settled = Some(i);
                        open = None;
                    },
                    Word::HandTo(person) => { handed_to = Some(person); },
                    Word::AskMore => {},
                }
            }
        }
        i += 1;
    }
    settled
}

/// An answer never opens a gate of the other kind, whatever else is true of it.
fn a_bound_gate_needs_a_bound_answer(gate_run: Option<u64>, run: u64, run_held: bool) -> (out: bool)
    ensures !out,
{
    matches!(gate_answer::find(true, gate_run, run, run_held), Found::Open)
}

}
