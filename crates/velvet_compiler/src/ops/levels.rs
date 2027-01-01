//! Bounded merge trees and supervision. Resources are reserved for all
//! restarts, including re-entry at lower levels after an ancestor restart.
use super::{Context, Meta, Stage, U32, ceil, charge, list, mul, neg, sum};
use crate::{Check, Cost, Proof, Ty, need, number};

struct Tree {
    populations: Vec<i64>,
    fan: i64,
    depth: i64,
    lanes: i64,
    nodes: i64,
}

impl Tree {
    fn build(p: &mut Proof, n: i64, d: &str, f: &str, w: &str) -> Check<Self> {
        let depth = number(d, 1, 32)?;
        let fan = number(f, 2, 1024)?;
        let lanes = number(w, 1, 10_000)?.min(n).max(1);
        let mut populations = Vec::with_capacity(33);
        let mut count = n;
        populations.push(count);
        for level in 0..depth {
            let parents = ceil(count, fan)?;
            need(mul(parents, fan)? >= count, "E_CAPACITY")?;
            if parents > 0 {
                need(mul(sum(&[parents, -1])?, fan)? < count, "E_CAPACITY")?;
            }
            contraction(p, level, count, fan, parents)?;
            populations.push(parents);
            count = parents;
        }
        need(count <= 1, "E_DEPTH")?;
        p.rank("levels", depth)?;
        let nodes = sum(&populations)?;
        p.note("populations", &format!("{populations:?}"))?;
        Ok(Self {
            populations,
            fan,
            depth,
            lanes,
            nodes,
        })
    }

    fn merge_cost(&self, n: i64, row: i64, run: i64) -> Check<Cost> {
        let d = self.depth;
        let f = self.fan;
        let scans = sum(&[2, mul(2, run)?, mul(d, sum(&[f, 3])?)?])?;
        let work = sum(&[1, mul(self.nodes, sum(&[f, 1])?)?, mul(n, scans)?])?;
        let size = sum(&[row, 8])?;
        let buffers = mul(mul(2, n)?, size)?;
        let cursors = mul(self.lanes, sum(&[mul(f, 16)?, size])?)?;
        let space = sum(&[buffers, mul(16, self.nodes)?, cursors])?;
        Ok(charge(work, self.lanes, space))
    }

    fn compact(&self, p: &mut Proof, xs: &Ty, horizon: &str) -> Check<Stage> {
        let h = number(horizon, 0, U32)?;
        let (_, top, runs) = xs.list()?;
        let (_, limit, row) = runs.list()?;
        schema(row)?;
        let count = mul(top, limit)?;
        let out = list(0, count, row.clone())?;
        snapshots(p, h)?;
        let d = self.depth;
        let rows: &[&[i64]] = &[&[0, 0, 1], &[0, 1, -1], &[count, -1, 0]];
        p.goal("retained", rows, &[count, 0, -1])?;
        p.goal("rewrite", rows, &[0, d, neg(d)?])?;
        if count > 0 {
            p.rank("records", count)?;
        }
        let traffic = mul(d, count)?;
        p.note(
            "compact",
            &format!("horizon={h} tombstones=keep reads={traffic} writes={traffic}"),
        )?;
        let cost = self.merge_cost(count, row.size()?, limit)?;
        Ok((
            out,
            cost,
            Meta {
                compacted: true,
                stream: None,
            },
        ))
    }

    fn attempts(&self, p: &mut Proof, retries: i64) -> Check<i64> {
        let mut total = 1;
        let mut factor = 1;
        let multiplier = sum(&[retries, 1])?;
        p.rank("attempts", multiplier)?;
        // The root starts once. Each child starts once per initial parent
        // attempt, then at most retries additional times under that parent.
        for (j, &n) in self.populations.iter().rev().skip(1).enumerate() {
            let limit = mul(n, factor)?;
            factor = mul(factor, multiplier)?;
            let started = mul(n, factor)?;
            total = sum(&[total, started])?;
            let rows: &[&[i64]] = &[&[0, 1, 0], &[limit, -1, 0], &[0, retries, -1], &[0, 0, 1]];
            p.goal(&format!("starts{j}"), rows, &[started, -1, -1])?;
        }
        Ok(total)
    }

    fn supervise(
        &self,
        ctx: &mut Context<'_>,
        xs: &Ty,
        r: &str,
        policy: &str,
        raw: &str,
    ) -> Check<Stage> {
        let retries = number(r, 0, 100)?;
        need(
            matches!(policy, "one_for_one" | "one_for_all"),
            "E_STRATEGY",
        )?;
        let (lo, n, item) = xs.list()?;
        let result = ctx.expression(raw, "x", item)?;
        let out = list(lo, n, result)?;
        let total = self.attempts(ctx.proof, retries)?;
        ctx.proof.note(
            "supervisor",
            &format!("{policy} retries={retries} attempts={total}"),
        )?;
        let space = sum(&[mul(32, sum(&[1, self.nodes])?)?, out.size()?])?;
        let cost = charge(sum(&[total, self.nodes])?, self.lanes, space);
        Ok((out, cost, Meta::default()))
    }
}

fn schema(row: &Ty) -> Check<()> {
    need(
        matches!(row,Ty::Record(fields) if fields.len()==4),
        "E_SCHEMA",
    )?;
    need(matches!(row.field("key")?, Ty::Int(..)), "E_KEY")?;
    need(row.field("version")?.range()?.0 >= 0, "E_VERSION")?;
    need(
        matches!(row.field("tombstone")?, Ty::Bool | Ty::Exact(_)),
        "E_TOMBSTONE",
    )?;
    row.field("value")?;
    Ok(())
}

fn contraction(p: &mut Proof, level: i64, n: i64, f: i64, q: i64) -> Check<()> {
    p.goal(
        &format!("coverage{level}"),
        &[&[0, 1], &[n, -1]],
        &[mul(f, q)?, -1],
    )?;
    if n > 0 {
        let r: &[&[i64]] = &[
            &[-1, 0, 1],
            &[sum(&[f, -1])?, 1, neg(f)?],
            &[0, -1, f],
            &[n, -1, 0],
        ];
        p.goal(&format!("parents{level}"), r, &[0, 1, -1])?;
    }
    Ok(())
}

fn snapshots(p: &mut Proof, h: i64) -> Check<()> {
    // Snapshot s >= h. A discarded row with version v has a retained
    // winner w <= h. Either w > v or the winner's original ordinal is lower.
    let nh = neg(h)?;
    if h > 0 {
        let rows: &[&[i64]] = &[
            &[nh, 1, 0, 0],
            &[h, 0, 0, -1],
            &[-1, 0, -1, 1],
            &[0, 0, 1, 0],
        ];
        p.goal("visible", rows, &[0, 1, 0, -1])?;
        p.goal("superseded", rows, &[-1, 1, -1, 0])?;
    }
    // Equal versions: s >= h >= v and i < j imply both are visible and i wins.
    let ties: &[&[i64]] = &[
        &[nh, 1, 0, 0, 0],
        &[h, 0, -1, 0, 0],
        &[-1, 0, 0, -1, 1],
        &[0, 0, 1, 0, 0],
    ];
    p.goal("tie.visible", ties, &[0, 1, -1, 0, 0])?;
    p.goal("tie.ordinal", ties, &[-1, 0, 0, -1, 1])?;
    let newer = sum(&[nh, -1])?;
    p.goal("recent", &[&[newer, 1, 0], &[0, -1, 1]], &[newer, 0, 1])
}

pub(super) fn apply(ctx: &mut Context<'_>, op: &str, args: &[&str]) -> Check<Stage> {
    let &[id, d, f, w, ref rest @ ..] = args else {
        return Err("E_ARITY");
    };
    let xs = ctx.input(id)?;
    let tree = Tree::build(ctx.proof, xs.list()?.1, d, f, w)?;
    match (op, rest) {
        ("levels", [h]) => tree.compact(ctx.proof, xs, h),
        ("supervise", [r, policy, f]) => tree.supervise(ctx, xs, r, policy, f),
        _ => Err("E_ARITY"),
    }
}
