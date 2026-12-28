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

/// All that a server writes for this handler until its question is open, in the four
/// ways it can go: the wrapper may or may not report its own end, the question may or
/// may not have a deadline. A handler that is no wrapper does the work itself.
spec fn history(route: Route, reported: bool, timed: bool) -> Seq<Row> {
    let start = |step: u16| seq![Row::Started { step, fits: true }];
    let work = route.work;
    let asks = if timed { seq![Row::Timed { step: work }] } else { seq![] }
        + seq![Row::Asked { step: work, fits: true }];
    if route.work == route.handler {
        start(route.handler) + asks
    } else {
        let end = if reported { seq![Row::Succeeded { step: route.handler, fits: true }] } else { seq![] };
        start(route.handler) + end + start(work) + asks
    }
}

/// The first `n` rows without those that leave the run where it stands.
spec fn moves(rows: Seq<(u64, Row)>, n: int) -> Seq<Row>
    decreases n,
{
    if n <= 0 {
        seq![]
    } else if rows[n - 1].1 is Aside {
        moves(rows, n - 1)
    } else {
        moves(rows, n - 1).push(rows[n - 1].1)
    }
}

/// The server died somewhere on its way through this handler, whatever was resumed or
/// gated in between, and no row is missing.
spec fn cut_short(route: Route, failed_at: u64, rows: Seq<(u64, Row)>) -> bool {
    &&& forall|i: int| 0 <= i < rows.len() ==> (#[trigger] rows[i]).0 == failed_at + 1 + i
    &&& exists|reported: bool, timed: bool| #[trigger]
        moves(rows, rows.len() as int).is_prefix_of(history(route, reported, timed))
}

/// The stage that the last move leaves the handler in.
spec fn reached(route: Route, moves: Seq<Row>) -> Stage {
    if moves.len() == 0 {
        Stage::Failed
    } else {
        match moves.last() {
            Row::Started { step, .. } =>
                if step == route.handler { Stage::HandlerBegan } else { Stage::WorkBegan },
            Row::Succeeded { .. } => Stage::WrapperDone,
            Row::Timed { .. } => Stage::Timed,
            _ => Stage::Asking,
        }
    }
}

/// The contract of `next_stage` for the moves that a handler makes.
spec fn goes_to(route: Route, stage: Stage, row: Row, next: Stage) -> bool {
    match (stage, row) {
        (Stage::Failed, Row::Started { step, fits: true }) =>
            step == route.handler && next is HandlerBegan,
        (Stage::HandlerBegan | Stage::WrapperDone, Row::Started { step, fits: true }) =>
            route.work != route.handler && step == route.work && next is WorkBegan,
        (Stage::HandlerBegan, Row::Succeeded { step, fits: true }) =>
            route.work != route.handler && step == route.handler && next is WrapperDone,
        (Stage::HandlerBegan, Row::Asked { step, fits: true }) =>
            route.work == route.handler && step == route.work && next is Asking,
        (Stage::HandlerBegan, Row::Timed { step }) =>
            route.work == route.handler && step == route.work && next is Timed,
        (Stage::WorkBegan, Row::Timed { step }) => step == route.work && next is Timed,
        (Stage::WorkBegan | Stage::Timed, Row::Asked { step, fits: true }) =>
            step == route.work && next is Asking,
        _ => false,
    }
}

/// Such rows exist: the wrapper began, somebody resumed the run, and the step that does
/// the work began.
proof fn a_handler_can_be_cut_short(route: Route)
    requires route.work != route.handler,
    ensures cut_short(route, 7, seq![
        (8u64, Row::Started { step: route.handler, fits: true }),
        (9u64, Row::Aside),
        (10u64, Row::Started { step: route.work, fits: true }),
    ]),
{
    let rows = seq![
        (8u64, Row::Started { step: route.handler, fits: true }),
        (9u64, Row::Aside),
        (10u64, Row::Started { step: route.work, fits: true }),
    ];
    reveal_with_fuel(moves, 4);
    let (seen, whole) = (moves(rows, 3), history(route, false, false));
    assert(seen =~= seq![rows[0].1, rows[2].1]);
    assert(whole[0] == rows[0].1 && whole[1] == rows[2].1 && whole.len() == 3);
    assert(whole.subrange(0, 2) =~= seen);
    assert(moves(rows, rows.len() as int).is_prefix_of(history(route, false, false)));
}

proof fn moves_grow(rows: Seq<(u64, Row)>, n: int, m: int)
    requires 0 <= n <= m <= rows.len(),
    ensures moves(rows, n).is_prefix_of(moves(rows, m)),
    decreases m - n,
{
    if n < m {
        moves_grow(rows, n, m - 1);
    }
}

/// Reads the rows behind an action failure. The run goes on with a step only
/// if the plan names it for the failure, no row says that it is done, the journal
/// began it at most once, and the rows follow the failure without a gap. Resumes
/// and gates may stand anywhere between them. And a run that was cut short inside its
/// handler does go on: with the handler until something else began or the wrapper was
/// done, with the step that does the work after that.
fn recover(route: Route, failed_at: u64, rows: &[(u64, Row)], stands_there: bool) -> (out: Option<u16>)
    requires failed_at + rows@.len() <= u64::MAX,
    ensures
        out matches Some(step) ==> {
            &&& step == route.handler || step == route.work
            &&& forall|i: int| 0 <= i < rows@.len() ==> !done((#[trigger] rows@[i]).1, step)
            &&& forall|i: int, j: int| 0 <= i < j < rows@.len()
                ==> !(began((#[trigger] rows@[i]).1, step) && began((#[trigger] rows@[j]).1, step))
            &&& forall|i: int| 0 <= i < rows@.len() ==> (#[trigger] rows@[i]).0 == failed_at + 1 + i
        },
        cut_short(route, failed_at, rows@) ==> {
            let seen = moves(rows@, rows@.len() as int).len();
            &&& seen == 0 ==> out == (if stands_there { Some(route.handler) } else { None })
            &&& seen == 1 ==> out == Some(route.handler)
            &&& seen > 1 ==> out == Some(route.work)
        },
{
    let mut stage = Stage::Failed;
    let mut seq = failed_at;
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            failed_at + rows@.len() <= u64::MAX,
            seq == failed_at + i,
            cut_short(route, failed_at, rows@) ==> stage == reached(route, moves(rows@, i as int)),
            stage is Failed ==> forall|j: int| 0 <= j < i ==> !began((#[trigger] rows@[j]).1, route.handler),
            stage is Failed ==> forall|j: int| 0 <= j < i ==> !began((#[trigger] rows@[j]).1, route.work),
            forall|j: int| 0 <= j < i ==> (#[trigger] rows@[j]).0 == failed_at + 1 + j,
            forall|j: int| 0 <= j < i ==> !done((#[trigger] rows@[j]).1, route.work),
            stage is Failed || stage is HandlerBegan ==> forall|j: int| 0 <= j < i ==> !done((#[trigger] rows@[j]).1, route.handler),
            forall|j: int, k: int| 0 <= j < k < i
                ==> !(began((#[trigger] rows@[j]).1, route.handler) && began((#[trigger] rows@[k]).1, route.handler)),
            stage is HandlerBegan || stage is WrapperDone ==> route.work != route.handler ==> forall|j: int| 0 <= j < i ==> !began((#[trigger] rows@[j]).1, route.work),
            route.work != route.handler ==> forall|j: int, k: int| 0 <= j < k < i
                ==> !(began((#[trigger] rows@[j]).1, route.work) && began((#[trigger] rows@[k]).1, route.work)),
        decreases rows@.len() - i,
    {
        let (at, row) = rows[i];
        proof {
            if cut_short(route, failed_at, rows@) {
                next_move(route, failed_at, rows@, i as int);
            }
        }
        if !handler_reach::adjacent(seq, at) {
            return None;
        }
        stage = handler_reach::next_stage(route, stage, row)?;
        seq = at;
        i += 1;
    }
    proof {
        if cut_short(route, failed_at, rows@) {
            last_move(route, failed_at, rows@);
        }
    }
    handler_reach::goes_on_with(route, stage, stands_there)
}

/// Row `n` of a handler that was cut short leads from the stage before it to the next.
proof fn next_move(route: Route, failed_at: u64, rows: Seq<(u64, Row)>, n: int)
    requires
        0 <= n < rows.len(),
        cut_short(route, failed_at, rows),
    ensures
        rows[n].0 == failed_at + 1 + n,
        rows[n].1 is Aside ==> moves(rows, n + 1) == moves(rows, n),
        !(rows[n].1 is Aside) ==> goes_to(
            route,
            reached(route, moves(rows, n)),
            rows[n].1,
            reached(route, moves(rows, n + 1)),
        ),
{
    let all = moves(rows, rows.len() as int);
    let (before, now) = (moves(rows, n), moves(rows, n + 1));
    moves_grow(rows, n + 1, rows.len() as int);
    let (reported, timed) = choose|reported: bool, timed: bool|
        #[trigger] all.is_prefix_of(history(route, reported, timed));
    let whole = history(route, reported, timed);
    if !(rows[n].1 is Aside) {
        let k = before.len() as int;
        assert(now == before.push(rows[n].1));
        assert(now.is_prefix_of(whole));
        assert(now.last() == whole[k] && rows[n].1 == whole[k]);
        assert(k > 0 ==> before.last() == now[k - 1] && now[k - 1] == whole[k - 1]);
        in_order(route, reported, timed, k);
    }
}

/// Every place of a whole history follows the one before it.
proof fn in_order(route: Route, reported: bool, timed: bool, k: int)
    requires 0 <= k < history(route, reported, timed).len(),
    ensures
        ({
            let whole = history(route, reported, timed);
            goes_to(
                route,
                if k == 0 { Stage::Failed } else { reached(route, seq![whole[k - 1]]) },
                whole[k],
                reached(route, seq![whole[k]]),
            )
        }),
{
    let whole = history(route, reported, timed);
    assert(whole.len() <= 5);
    assert(k == 0 || k == 1 || k == 2 || k == 3 || k == 4);
}

proof fn last_move(route: Route, failed_at: u64, rows: Seq<(u64, Row)>)
    requires cut_short(route, failed_at, rows),
    ensures
        ({
            let seen = moves(rows, rows.len() as int);
            &&& seen.len() == 0 <==> reached(route, seen) is Failed
            &&& seen.len() == 1 <==> reached(route, seen) is HandlerBegan
        }),
{
    let seen = moves(rows, rows.len() as int);
    let (reported, timed) = choose|reported: bool, timed: bool|
        #[trigger] seen.is_prefix_of(history(route, reported, timed));
    let whole = history(route, reported, timed);
    assert(whole.len() <= 5);
    assert(forall|i: int| 0 <= i < seen.len() ==> seen[i] == whole[i]);
    assert(seen.len() <= 1 || seen.last() == whole[seen.len() - 1]);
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
