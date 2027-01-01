//! Arithmetic and boundary decisions used by the proof producer and replay kernel.
#![forbid(unsafe_code)]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r.is_some() ==> (r.unwrap() as int) == (value as int) * (weight as int),
    r.is_none() ==> (value as int) * (weight as int) > i128::MAX ||
                    (value as int) * (weight as int) < i128::MIN,
))]
pub(crate) fn scale(value: i128, weight: i128) -> Option<i128> {
    value.checked_mul(weight)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r.is_some() ==> (r.unwrap() as int) == (before as int) - (term as int),
    r.is_none() ==> (before as int) - (term as int) > i128::MAX ||
                    (before as int) - (term as int) < i128::MIN,
))]
pub(crate) fn subtract(before: i128, term: i128) -> Option<i128> {
    before.checked_sub(term)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r == if constant { value >= 0 } else { value == 0 },
))]
pub(crate) fn accepts(constant: bool, value: i128) -> bool {
    value == 0 || (constant && value > 0)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r == (0 <= producer < consumer),
))]
pub(crate) fn edge(producer: i64, consumer: i64) -> bool {
    producer >= 0 && producer < consumer
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r == (1 <= k <= n && 2 <= n <= 64),
))]
pub(crate) fn quorum(k: i64, n: i64) -> bool {
    k > 0 && k <= n && n != 1 && n <= 64
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r.is_some() ==> 0 <= (r.unwrap() as int) < (fuel as int) &&
                    (r.unwrap() as int) + (used as int) == (fuel as int),
    r.is_none() ==> used <= 0 || used > fuel,
))]
pub(crate) fn spend(fuel: i64, used: i64) -> Option<i64> {
    if used <= 0 || used > fuel {
        return None;
    }
    fuel.checked_sub(used)
}

// The proof issuer uses exactly these deltas for enqueue, completion and retirement.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r ==> 3 * (du as int) + 2 * (dp as int) + (dr as int) == -1,
    r ==> du + dp + dr <= 0,
    r == ((du == -1 && dp == 1 && dr == 0) ||
          (du == 0 && dp == -1 && dr == 1) ||
          (du == 0 && dp == 0 && dr == -1)),
))]
pub(crate) fn transition(du: i64, dp: i64, dr: i64) -> bool {
    matches!((du, dp, dr), (-1, 1, 0) | (0, -1, 1) | (0, 0, -1))
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r == (0 <= amount && 0 <= reserved && reserved + amount <= limit),
))]
pub(crate) fn fits(reserved: i64, amount: i64, limit: i64) -> bool {
    if reserved < 0 || amount < 0 {
        return false;
    }
    match reserved.checked_add(amount) {
        Some(used) => used <= limit,
        None => false,
    }
}

// A writer cannot share any previously claimed domain. Readers can only share with readers.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r == (!previous_write && !next_write),
))]
pub(crate) fn share(previous_write: bool, next_write: bool) -> bool {
    !(previous_write || next_write)
}

// The premise values below are evaluations at one arbitrary assignment.
// This is the implication rule. Connecting an IR edge to its actual premises
// is an obligation of the caller, outside this arithmetic theorem.
#[cfg(verus_keep_ghost)]
verus! {
    spec fn weighted(xs: Seq<int>, ws: Seq<int>, n: nat) -> int
        recommends n <= xs.len(), n <= ws.len()
        decreases n
    {
        if n == 0 { 0 } else {
            weighted(xs, ws, (n-1) as nat) + xs[n-1] * ws[n-1]
        }
    }

    proof fn sum_nonnegative(xs: Seq<int>, ws: Seq<int>, n: nat)
        requires
            n <= xs.len(), n <= ws.len(),
            forall |i:int| 0 <= i < n ==> 0 <= xs[i],
            forall |i:int| 0 <= i < n ==> 0 <= ws[i],
        ensures weighted(xs, ws, n) >= 0,
        decreases n
    {
        if n > 0 {
            sum_nonnegative(xs,ws,(n-1) as nat);
            let a = xs[n-1];
            let b = ws[n-1];
            assert(a >= 0 && b >= 0);
            assert(a*b >= 0) by(nonlinear_arith) requires a>=0, b>=0 {}
        }
    }

    proof fn consequence(xs: Seq<int>, ws: Seq<int>, s: int, goal: int, residual: int)
        requires
            s > 0, xs.len() == ws.len(), residual >= 0,
            forall |i:int| 0 <= i < xs.len() ==> 0 <= xs[i],
            forall |i:int| 0 <= i < ws.len() ==> 0 <= ws[i],
            s * goal == weighted(xs,ws,xs.len()) + residual,
        ensures goal >= 0,
    {
        sum_nonnegative(xs,ws,xs.len());
        assert(s*goal >= 0);
        assert(goal >= 0) by(nonlinear_arith) requires s>0, s*goal>=0 {}
    }

    proof fn bounded_round(limit:int, k:int, next:int)
        requires 0 <= k < limit, next == k+1,
        ensures 0 <= limit-next < limit-k,
    {}

    proof fn settled_quorum(n:int, k:int, ok:int, failed:int, pending:int)
        requires 1 <= k <= n, ok >= 0, failed >= 0, pending >= 0,
                 ok + failed + pending == n,
        ensures
            ok >= k ==> pending <= n-k,
            failed > n-k ==> ok + pending < k,
            !(ok >= k && failed > n-k),
    {}

    proof fn snapshot_winner(epoch:int, horizon:int, win:int, dropped:int, i:int, j:int)
        requires
            epoch >= horizon, 0 <= win <= horizon, 0 <= dropped <= horizon,
            win > dropped || (win == dropped && i < j),
        ensures
            win <= epoch,
            !(dropped > win || (dropped == win && j < i)),
    {}

    proof fn ordered_credit(w:int, p:int, r:int, next_p:int, next_r:int)
        requires
            w > 0, 0 <= p, 0 <= r, p+r <= w,
            (p+r<w && next_p==p+1 && next_r==r) ||
            (p>0 && next_p==p-1 && next_r==r+1) ||
            (r>0 && next_p==p && next_r==r-1),
        ensures
            0 <= next_p, 0 <= next_r, next_p + next_r <= w,
    {}
}
