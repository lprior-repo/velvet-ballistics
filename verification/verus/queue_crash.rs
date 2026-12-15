// Safety model of specs/QueueCrash.tla and queue/writer/flush.rs.
// Row offsets name distinct immutable events in submission order. The concrete
// workload has boundaries [0, 1, 3, 4]. A cursor counts retired groups.
// We assume a single writer, exact-key replay, selection of one whole group,
// atomic durable union on successful commit, and persistence across restart.
// Layout stays fixed across restarts. Rows and cursors are zero-based here
// and one-based in TLA+. Sets represent key membership, leaving ordering
// and multiplicity to QueueCrash.tla. Commit-before-retire is a protocol
// assumption. The model does not verify Fjall, control flow, or liveness.
use vstd::prelude::*;

verus! {

pub open spec fn layout(b: Seq<int>) -> bool {
    &&& 0 < b.len()
    &&& b[0] == 0
    &&& forall|i: int, j: int| 0 <= i < j < b.len() ==> b[i] < b[j]
}

pub open spec fn rows(start: int, end: int) -> ISet<int> {
    ISet::new(|i: int| start <= i < end)
}

// 'groups' is the durable frontier, independent of the volatile cursor.
// Acknowledgements never outrun the frontier. The exact prefix excludes
// partial groups, missing rows and extra keys.
pub open spec fn valid(b: Seq<int>, durable: ISet<int>, groups: int, cursor: int) -> bool {
    &&& layout(b)
    &&& 0 <= cursor <= groups < b.len()
    &&& durable == rows(0, b[groups])
}

pub proof fn initial(b: Seq<int>)
    requires
        layout(b),
    ensures
        valid(b, ISet::empty(), 0, 0),
{
    assert(ISet::<int>::empty() =~= rows(0, b[0]));
}

// A commit is visible before retirement. Replaying an acknowledged or
// unacknowledged group already in the prefix cannot change the frontier.
pub proof fn commit(b: Seq<int>, durable: ISet<int>, groups: int, cursor: int, after: ISet<int>)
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

// Retirement requires durable coverage. The last precondition is
// supplied by commit even when all rows in this group were duplicates.
pub proof fn retire(b: Seq<int>, durable: ISet<int>, groups: int, cursor: int)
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
pub proof fn restart(b: Seq<int>, durable: ISet<int>, groups: int, cursor: int)
    requires
        valid(b, durable, groups, cursor),
    ensures
        valid(b, durable, groups, 0),
        rows(0, b[cursor]).subset_of(durable),
{
    assert(b[cursor] <= b[groups]);
}

} // verus!
