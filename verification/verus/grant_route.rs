#[path = "../../crates/vb_runtime/src/runtime/registered_executor/gate_authority/grant_route.rs"]
mod grant_route;

use grant_route::{Authority, Check, Effect};
use vstd::prelude::*;

verus! {

/// `find` twice in production: the only row that fits, if there is exactly one.
fn only(rows: &[bool]) -> (out: Option<usize>)
    ensures
        out matches Some(at) ==> at < rows@.len() && rows@[at as int]
            && forall|i: int| 0 <= i < rows@.len() && #[trigger] rows@[i] ==> i == at,
        out is None ==> (forall|i: int| 0 <= i < rows@.len() ==> !#[trigger] rows@[i])
            || exists|i: int, j: int| 0 <= i < j < rows@.len() && #[trigger] rows@[i] && #[trigger] rows@[j],
{
    let mut first: Option<usize> = None;
    let mut second: Option<usize> = None;
    let mut i: usize = 0;
    while i < rows.len() && second.is_none()
        invariant
            i <= rows@.len(),
            first is None ==> second is None && forall|k: int| 0 <= k < i ==> !#[trigger] rows@[k],
            first matches Some(at) ==> at < i && rows@[at as int]
                && forall|k: int| 0 <= k < i && #[trigger] rows@[k] ==> k == at || second == Some(k as usize),
            second matches Some(at) ==> at < i && rows@[at as int]
                && first is Some && first->0 < at,
        decreases rows@.len() - i,
    {
        if rows[i] {
            if first.is_none() { first = Some(i); } else { second = Some(i); }
        }
        i += 1;
    }
    if grant_route::is_only(first.is_some(), second.is_some()) { first } else { None }
}

/// The grants that are shown for one action of a run. When the run has a gate
/// for it, the action runs only on a grant that a gate gave, with the approval
/// shown and in the journal exactly once.
fn dispatch(authority: Authority, shown: bool, gate_rows: &[bool], approvals: &[bool]) -> (out: bool)
    ensures
        out && (exists|i: int| 0 <= i < gate_rows@.len() && #[trigger] gate_rows@[i]) ==>
            authority is Gate && shown && exists|i: int| 0 <= i < approvals@.len() && #[trigger] approvals@[i],
        authority is Untrusted ==> !out,
{
    match grant_route::check_for(authority, shown) {
        Check::Refuse => false,
        Check::Approval => only(approvals).is_some(),
        Check::NoGate => {
            let mut i: usize = 0;
            while i < gate_rows.len()
                invariant
                    i <= gate_rows@.len(),
                    forall|k: int| 0 <= k < i ==> !#[trigger] gate_rows@[k],
                decreases gate_rows@.len() - i,
            {
                if gate_rows[i] { return false; }
                i += 1;
            }
            true
        },
    }
}

/// The rows of one action before a gate opens, each with the number of the call
/// that it concerns. If a call waits at the end, it is the last one that was
/// scheduled, and no row after that settled it.
fn waiting_call(rows: &[(Effect, u64)]) -> (out: Option<usize>)
    ensures out matches Some(at) ==> at < rows@.len() && rows@[at as int].0 is Schedules
        && forall|i: int| at < i < rows@.len() ==> (#[trigger] rows@[i]).0 is Nothing,
{
    let mut waiting: Option<usize> = None;
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            waiting matches Some(at) ==> at < i && rows@[at as int].0 is Schedules
                && forall|k: int| at < k < i ==> (#[trigger] rows@[k]).0 is Nothing,
        decreases rows@.len() - i,
    {
        let effect = rows[i].0;
        match grant_route::waits_after(waiting.is_some(), effect) {
            None => { return None; },
            Some(false) => { waiting = None; },
            Some(true) => {
                if let Effect::Schedules = effect { waiting = Some(i); }
            },
        }
        i += 1;
    }
    waiting
}

}
