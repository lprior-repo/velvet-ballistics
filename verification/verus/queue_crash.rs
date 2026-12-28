// Safety model of specs/QueueCrash.tla and queue/writer/flush.rs.
// Row offsets name distinct immutable events in submission order. The concrete
// workload has boundaries [0, 1, 3, 4]. A cursor counts retired groups.
// We assume a single writer, exact-key replay, correct span decoding,
// atomic durable union on successful commit, and persistence across restart.
// Layout stays fixed across restarts. Rows and cursors are zero-based here
// and one-based in TLA+. Sets represent key membership, leaving ordering
// and multiplicity to QueueCrash.tla. Commit-before-retire is a protocol
// assumption. The model does not verify Fjall, control flow, or liveness.
#[path = "../../crates/vb_storage/src/queue/writer/group/selection.rs"]
mod selection;

use selection::Selection;
use vstd::prelude::*;

verus! {

pub open spec fn layout(b: Seq<int>) -> bool {
    &&& 0 < b.len()
    &&& b[0] == 0
    &&& forall|i: int, j: int| 0 <= i < j < b.len() ==> b[i] < b[j]
}

pub open spec fn rows(start: int, end: int) -> Set<int> {
    Set::new(|i: int| start <= i < end)
}

// 'groups' is the durable frontier, independent of the volatile cursor.
// Acknowledgements never outrun the frontier. The exact prefix excludes
// partial groups, missing rows and extra keys.
pub open spec fn valid(b: Seq<int>, durable: Set<int>, groups: int, cursor: int) -> bool {
    &&& layout(b)
    &&& 0 <= cursor <= groups < b.len()
    &&& durable == rows(0, b[groups])
}

pub proof fn initial(b: Seq<int>)
    requires
        layout(b),
    ensures
        valid(b, Set::empty(), 0, 0),
{
    assert(Set::<int>::empty() =~= rows(0, b[0]));
}

// A commit is visible before retirement. Replaying an acknowledged or
// unacknowledged group already in the prefix cannot change the frontier.
pub proof fn commit(b: Seq<int>, durable: Set<int>, groups: int, cursor: int, after: Set<int>)
    requires
        valid(b, durable, groups, cursor),
        cursor + 1 < b.len(),
        after == durable.union(rows(b[cursor], b[cursor + 1]).difference(durable)),
    ensures
        durable.subset_of(after),
        cursor < groups ==> after == durable,
        cursor == groups ==> after.difference(durable) == rows(b[cursor], b[cursor + 1]),
        valid(
            b,
            after,
            if cursor < groups {
                groups
            } else {
                cursor + 1
            },
            cursor,
        ),
        rows(0, b[cursor + 1]).subset_of(after),
{
    assert(0 <= b[cursor]);
    if cursor < groups {
        assert(b[cursor + 1] <= b[groups]);
        assert(after =~= durable);
    } else {
        assert(b[cursor] < b[cursor + 1]);
        assert(after =~= rows(0, b[cursor + 1]));
        assert(after.difference(durable) =~= rows(b[cursor], b[cursor + 1]));
    }
}

// Bind the first decision at flush limit one to the abstract commit.
// The caller supplies the actual group span and the durable commit effect.
// The returned length reaches the next boundary and exhausts the limit.
exec fn select_and_commit(
    span: usize,
    pending: usize,
    Ghost(b): Ghost<Seq<int>>,
    Ghost(durable): Ghost<Set<int>>,
    Ghost(groups): Ghost<int>,
    Ghost(cursor): Ghost<int>,
    Ghost(after): Ghost<Set<int>>,
) -> (result: Selection)
    requires
        valid(b, durable, groups, cursor),
        cursor + 1 < b.len(),
        span == b[cursor + 1] - b[cursor],
        span <= pending,
        after == durable.union(rows(b[cursor], b[cursor] + span).difference(durable)),
    ensures
        result == Selection::Advance(span),
        span >= 1,
        valid(
            b,
            after,
            if cursor < groups {
                groups
            } else {
                cursor + 1
            },
            cursor,
        ),
        rows(0, b[cursor + 1]).subset_of(after),
{
    let result = selection::select_group(0, span, pending, 1);
    proof {
        assert(b[cursor] < b[cursor + 1]);
        commit(b, durable, groups, cursor, after);
    }
    result
}

// Retirement requires durable coverage. The last precondition is
// supplied by commit even when all rows in this group were duplicates.
pub proof fn retire(b: Seq<int>, durable: Set<int>, groups: int, cursor: int)
    requires
        valid(b, durable, groups, cursor),
        cursor + 1 < b.len(),
        rows(0, b[cursor + 1]).subset_of(durable),
    ensures
        valid(b, durable, groups, cursor + 1),
        cursor + 2 == b.len() ==> durable == rows(0, b[b.len() - 1]),
{
    if cursor == groups {
        assert(0 <= b[cursor]);
        assert(b[cursor] < b[cursor + 1]);
        assert(rows(0, b[cursor + 1]).contains(b[cursor]));
        assert(durable.contains(b[cursor]));
    }
}

// Covers exits before commit, after commit, and after retirement. The
// resubmitting caller starts at group zero with the same durable rows.
pub proof fn restart(b: Seq<int>, durable: Set<int>, groups: int, cursor: int)
    requires
        valid(b, durable, groups, cursor),
    ensures
        valid(b, durable, groups, 0),
        rows(0, b[cursor]).subset_of(durable),
{
    assert(b[cursor] <= b[groups]);
}

// Row order for groups [(73,0)], [(74,0),(73,1)], [(74,1)].
pub open spec fn mixed_key(row: int) -> (int, int) {
    (73 + row % 2, row / 2)
}

pub open spec fn run_prefix_length(groups: int, run: int) -> int {
    if run == 73 {
        if groups < 2 {
            groups
        } else {
            2
        }
    } else if run == 74 && groups >= 2 {
        groups - 1
    } else {
        0
    }
}

// Logical keys only. This does not verify the journal encoding or storage.
pub proof fn mixed_run_projection(durable: Set<int>, groups: int, cursor: int, i: int, j: int)
    requires
        valid(seq![0int, 1, 3, 4], durable, groups, cursor),
        0 <= i < 4,
        0 <= j < 4,
    ensures
        mixed_key(0) == (73int, 0int),
        mixed_key(1) == (74int, 0int),
        mixed_key(2) == (73int, 1int),
        mixed_key(3) == (74int, 1int),
        (mixed_key(i) == mixed_key(j)) <==> i == j,
        durable.contains(i) <==> mixed_key(i).1 < run_prefix_length(groups, mixed_key(i).0),
        durable.contains(1) <==> durable.contains(2),
        mixed_key(i).1 < run_prefix_length(cursor, mixed_key(i).0) ==> durable.contains(i),
{
}

} // verus!
