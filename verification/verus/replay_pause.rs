#[path = "../../crates/vb_storage/src/recovery/complete_scalar/driver/pause.rs"]
mod pause;

use pause::{Loose, Work};
use vstd::prelude::*;

verus! {

/// What one row does to a replay, as far as an image could lose it.
enum Step {
    Starts,
    Suspends,
    Resumes,
    Succeeds,
    FailsUndecided,
    SetsTimer,
    ChoosesRetry,
    IssuesTicket,
    GivesUp,
    Settles,
    WritesAnswer,
    ClosesQuestion,
    AsksForRetry,
    Ends,
}

struct At {
    begun: bool,
    over: bool,
    work: Work,
    loose: Loose,
}

spec fn holds_more_than_an_image(at: At) -> bool {
    at.work is HalfDone || at.loose.outcome_owed || at.loose.ticket_chosen
        || at.loose.checkpoint_unproven || at.loose.answer_held
}

fn one_row(at: At, row: &Step) -> (out: At)
    ensures
        leaves_something_open(*row) ==> holds_more_than_an_image(out) || out.over,
{
    let At { begun, over, work, loose } = at;
    match row {
        Step::Starts => At { begun: true, over, work: Work::HalfDone, loose },
        Step::Suspends => At { begun, over, work: Work::Suspended, loose },
        Step::Resumes => At { begun, over, work: Work::HalfDone, loose },
        Step::Succeeds => At { begun, over, work: Work::None, loose },
        Step::FailsUndecided => At { begun, over, work: Work::HalfDone, loose },
        Step::SetsTimer => At { begun, over, work: Work::RetryTimer, loose },
        Step::ChoosesRetry => At { begun, over, work, loose: Loose { ticket_chosen: true, ..loose } },
        Step::IssuesTicket => At { begun, over, work: Work::Suspended, loose: Loose { ticket_chosen: false, ..loose } },
        Step::GivesUp => At { begun, over, work: Work::None, loose: Loose { outcome_owed: true, ..loose } },
        Step::Settles => At { begun, over, work, loose: Loose { outcome_owed: false, ..loose } },
        Step::WritesAnswer => At { begun, over, work, loose: Loose { answer_held: true, ..loose } },
        Step::ClosesQuestion => At { begun, over, work: Work::None, loose: Loose { answer_held: false, ..loose } },
        Step::AsksForRetry => At { begun, over, work, loose: Loose { checkpoint_unproven: true, ..loose } },
        Step::Ends => At { begun, over: true, work, loose },
    }
}

spec fn leaves_something_open(row: Step) -> bool {
    row is Starts || row is FailsUndecided || row is ChoosesRetry || row is GivesUp
        || row is WritesAnswer || row is AsksForRetry
}

/// However the rows of a run came, a replay is stored only where an image holds all of it:
/// the run has begun and is not over, and no step, choice, proof, answer or outcome is half
/// done. So it is never stored right behind a row that leaves one of these open.
fn stored_behind(rows: &[Step]) -> (out: (Ghost<At>, bool))
    ensures
        out.1 ==> out.0@.begun && !out.0@.over && !holds_more_than_an_image(out.0@),
        rows@.len() > 0 && leaves_something_open(rows@[rows@.len() - 1]) ==> !out.1,
        rows@.len() == 0 ==> !out.1,
{
    let none = Loose { outcome_owed: false, ticket_chosen: false, checkpoint_unproven: false, answer_held: false };
    let mut at = At { begun: false, over: false, work: Work::None, loose: none };
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            i == 0 ==> !at.begun,
            i > 0 && leaves_something_open(rows@[i - 1]) ==> holds_more_than_an_image(at) || at.over,
        decreases rows@.len() - i,
    {
        at = one_row(at, &rows[i]);
        i += 1;
    }
    let stored = pause::may_store(at.begun, at.over, at.work, at.loose);
    (Ghost(at), stored)
}

}
