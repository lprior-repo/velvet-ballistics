#[path = "../../crates/vb_runtime/src/recovery/full/action_failure_routing/handler_reach.rs"]
mod handler_reach;

use handler_reach::{Route, Row, Stage};
use vstd::prelude::*;

verus! {

/// The journal says that this step has done its work.
spec fn done(row: Row, step: u16) -> bool {
    row matches Row::Succeeded { step: at, .. } && at == step
}

/// The journal says that this step began.
spec fn began(row: Row, step: u16) -> bool {
    row matches Row::Started { step: at, .. } && at == step
}

/// Reads the rows behind an action failure. The run goes on with a step only
/// if the plan names it for the failure, no row says that it is done, the journal
/// began it at most once, and the rows follow the failure without a gap. Resumes
/// and gates may stand anywhere between them. A plan never makes a wrapper its own
/// body.
fn recover(route: Route, failed_at: u64, rows: &[(u64, Row)], stands_there: bool) -> (out: Option<u16>)
    requires route.wrapped <==> route.work != route.handler,
    ensures
        out matches Some(step) ==> {
            &&& step == route.handler || step == route.work
            &&& forall|i: int| 0 <= i < rows@.len() ==> !done((#[trigger] rows@[i]).1, step)
            &&& forall|i: int, j: int| 0 <= i < j < rows@.len()
                ==> !(began((#[trigger] rows@[i]).1, step) && began((#[trigger] rows@[j]).1, step))
            &&& forall|i: int| 0 <= i < rows@.len() ==> (#[trigger] rows@[i]).0 == failed_at + 1 + i
        },
{
    let mut stage = Stage::Failed;
    let mut seq = failed_at;
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            route.wrapped <==> route.work != route.handler,
            seq == failed_at + i,
            stage is Failed ==> forall|j: int| 0 <= j < i ==> !began((#[trigger] rows@[j]).1, route.handler),
            stage is Failed ==> forall|j: int| 0 <= j < i ==> !began((#[trigger] rows@[j]).1, route.work),
            forall|j: int| 0 <= j < i ==> (#[trigger] rows@[j]).0 == failed_at + 1 + j,
            forall|j: int| 0 <= j < i ==> !done((#[trigger] rows@[j]).1, route.work),
            stage is Failed || stage is HandlerBegan ==> forall|j: int| 0 <= j < i ==> !done((#[trigger] rows@[j]).1, route.handler),
            forall|j: int, k: int| 0 <= j < k < i
                ==> !(began((#[trigger] rows@[j]).1, route.handler) && began((#[trigger] rows@[k]).1, route.handler)),
            stage is HandlerBegan || stage is WrapperDone ==> route.wrapped ==> forall|j: int| 0 <= j < i ==> !began((#[trigger] rows@[j]).1, route.work),
            route.wrapped ==> forall|j: int, k: int| 0 <= j < k < i
                ==> !(began((#[trigger] rows@[j]).1, route.work) && began((#[trigger] rows@[k]).1, route.work)),
        decreases rows@.len() - i,
    {
        let (at, row) = rows[i];
        if !handler_reach::adjacent(seq, at) {
            return None;
        }
        stage = handler_reach::next_stage(route, stage, row)?;
        seq = at;
        i += 1;
    }
    handler_reach::goes_on_with(route, stage, stands_there)
}

/// However often the run was resumed, its handler is where it was.
fn resume(route: Route, stage: Stage, times: u32) -> (out: Option<Stage>)
    ensures out == Some(stage),
{
    let mut at = stage;
    let mut i: u32 = 0;
    while i < times
        invariant i <= times, at == stage,
        decreases times - i,
    {
        at = handler_reach::next_stage(route, at, Row::Aside)?;
        i += 1;
    }
    Some(at)
}

}
