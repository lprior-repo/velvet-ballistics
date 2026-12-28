#[path = "../../crates/vb_runtime/src/shard/lifecycle/owned_activation/prefix/order.rs"]
mod order;

use order::{Row, Seen, Step};
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind { Accepted, Plain, Budgeted, Compatibility, Tenant, Origin, Other }

spec fn count(rows: Seq<Kind>, kind: Kind) -> int
    decreases rows.len(),
{
    if rows.len() == 0 { 0 } else { count(rows.drop_last(), kind) + if rows.last() == kind { 1int } else { 0 } }
}

fn row(kind: Kind) -> (out: Row)
    ensures out == (match kind {
        Kind::Accepted => Row::Accepted,
        Kind::Plain => Row::Admitted { budgeted: false },
        Kind::Budgeted => Row::Admitted { budgeted: true },
        Kind::Compatibility => Row::Compatibility,
        Kind::Tenant => Row::Tenant,
        Kind::Origin => Row::Origin,
        Kind::Other => Row::Other,
    }),
{
    match kind {
        Kind::Accepted => Row::Accepted,
        Kind::Plain => Row::Admitted { budgeted: false },
        Kind::Budgeted => Row::Admitted { budgeted: true },
        Kind::Compatibility => Row::Compatibility,
        Kind::Tenant => Row::Tenant,
        Kind::Origin => Row::Origin,
        Kind::Other => Row::Other,
    }
}

spec fn one(flag: bool) -> int { if flag { 1 } else { 0 } }

/// Any rows of a run, each with its run and its number. Whatever is accepted
/// begins with the acceptance and one admission, numbers its rows from zero
/// without a gap, holds every other row once at most and no row of a run that
/// was driven, and has a time origin exactly when a budget needs one. So an
/// accepted prefix has five rows at most, and activating it again finds the
/// same run or refuses.
fn parse(rows: &[(Kind, bool, u64)]) -> (out: Option<Seen>)
    ensures out matches Some(seen) ==> {
        let kinds = Seq::new(rows@.len(), |i: int| rows@[i].0);
        &&& 2 <= rows@.len() <= 5
        &&& kinds[0] is Accepted && (kinds[1] is Plain || kinds[1] is Budgeted)
        &&& forall|i: int| 0 <= i < rows@.len() ==> (#[trigger] rows@[i]).1 && rows@[i].2 == i
        &&& count(kinds, Kind::Other) == 0 && count(kinds, Kind::Compatibility) <= 1
        &&& count(kinds, Kind::Tenant) <= 1
        &&& count(kinds, Kind::Origin) == one(kinds[1] is Budgeted)
        &&& seen.next == rows@.len()
    },
{
    let mut seen = order::start();
    let mut i: usize = 0;
    let ghost kinds = Seq::new(rows@.len(), |k: int| rows@[k].0);
    while i < rows.len()
        invariant
            i <= rows@.len(), seen.next == i,
            kinds == Seq::new(rows@.len(), |k: int| rows@[k].0),
            forall|k: int| 0 <= k < i ==> (#[trigger] rows@[k]).1 && rows@[k].2 == k,
            i > 0 ==> kinds[0] is Accepted,
            i > 1 ==> (kinds[1] is Plain || kinds[1] is Budgeted) && seen.budgeted == (kinds[1] is Budgeted),
            i <= 1 ==> !seen.budgeted && !seen.compatibility && !seen.tenant && !seen.origin,
            seen.origin ==> seen.budgeted,
            i > 1 ==> i == 2 + one(seen.compatibility) + one(seen.tenant) + one(seen.origin),
            count(kinds.take(i as int), Kind::Other) == 0,
            count(kinds.take(i as int), Kind::Compatibility) == one(seen.compatibility),
            count(kinds.take(i as int), Kind::Tenant) == one(seen.tenant),
            count(kinds.take(i as int), Kind::Origin) == one(seen.origin),
        decreases rows@.len() - i,
    {
        let (kind, same_run, seq) = rows[i];
        match order::read(seen, row(kind), same_run, seq) {
            Step::Goes(after) => { seen = after; },
            _ => { return None; },
        }
        proof {
            let grown = kinds.take(i + 1);
            assert(grown.drop_last() =~= kinds.take(i as int));
            assert(grown.last() == kind);
        }
        i += 1;
    }
    assert(kinds.take(i as int) =~= kinds);
    if i >= 2 && order::has_origin(seen) { Some(seen) } else { None }
}

}
