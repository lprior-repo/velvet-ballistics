//! Discovery is unique even for cyclic data. The topology of the plan itself
//! remains acyclic. Each scan is charged at the full degree ceiling.
use super::{Context, Meta, Stage, U32, ceil, charge, laws::Join, list, mul, neg, sum};
use crate::{Check, Proof, Ty, need, number};

struct Graph {
    n: i64,
    degree: i64,
}

impl Graph {
    fn parse(rows: &Ty, lattice: bool) -> Check<Self> {
        let (lo, n, row) = rows.list()?;
        need(lo == n && n > 0, "E_GRAPH_SIZE")?;
        let edges = if lattice {
            need(
                matches!(row,Ty::Record(fields) if fields.len()==2),
                "E_SEED",
            )?;
            row.field("seed")?.range()?;
            row.field("edges")?
        } else {
            row
        };
        let (_, degree, id) = edges.list()?;
        let (low, high) = id.range()?;
        need(low >= 0 && high < n, "E_ENDPOINT")?;
        Ok(Self { n, degree })
    }

    fn scan(&self, p: &mut Proof, edges: i64) -> Check<()> {
        let d = self.degree;
        let last = sum(&[self.n, -1])?;
        // k admitted vertices, s charged scans, m next admissions to scan.
        let rows: &[&[i64]] = &[
            &[0, 1, 0, 0],
            &[last, -1, 0, 0],
            &[0, 0, 1, 0],
            &[0, d, -1, 0],
            &[0, 0, 0, 1],
            &[d, 0, 0, -1],
        ];
        p.goal("scan_step", rows, &[d, d, -1, -1])?;
        p.goal("scan_limit", rows, &[edges, 0, -1, -1])?;
        p.rank("vertices", self.n)?;
        if d > 0 {
            p.rank("neighbors", d)?;
        }
        Ok(())
    }

    fn traversal_result(&self, p: &mut Proof, mode: &str, width: i64) -> Check<Ty> {
        let n = self.n;
        let last = sum(&[n, -1])?;
        let id = Ty::Int(0, last);
        match mode {
            "topo" => {
                let ok = list(n, n, id.clone())?;
                let blocked = list(1, n, id)?;
                Ok(Ty::Result(Box::new(ok), Box::new(blocked)))
            }
            "partition" => {
                // ID = width*q+r. Keep width in the goal, so the strict
                // integer bound is expressible even for rational relaxation.
                let high = ceil(n, width)?;
                let nw = neg(width)?;
                let top = sum(&[mul(high, width)?, -1])?;
                let rows: &[&[i64]] = &[&[last, -1, 0], &[0, 1, nw], &[0, 0, 1]];
                p.goal("bucket", rows, &[top, 0, nw])?;
                list(width, width, list(0, high, id)?)
            }
            _ => list(1, n, id),
        }
    }

    fn traverse(&self, p: &mut Proof, params: &[&str]) -> Check<Stage> {
        let &[mode, root, depth, nodes, edges, width] = params else {
            return Err("E_ARITY");
        };
        let n = self.n;
        let last = sum(&[n, -1])?;
        let root = number(root, 0, last)?;
        let depth = number(depth, 0, last)?;
        let limit = number(nodes, n, U32)?;
        let budget = number(edges, mul(n, self.degree)?, U32)?;
        let max = match mode {
            "topo" if root == 0 && depth == last => 1,
            "bfs" | "dfs" | "worklist" | "postorder" => 1,
            "partition" | "frontier" => n,
            _ => return Err("E_TRAVERSAL"),
        };
        let width = number(width, 1, max)?;
        self.scan(p, budget)?;
        pending(p, n)?;
        if depth > 0 && mode != "topo" {
            depth_step(p, depth)?;
        }
        p.goal("vertex_limit", &[&[0, 1], &[n, -1]], &[limit, -1])?;
        let work = sum(&[1, mul(8, n)?, mul(mul(4, n)?, self.degree)?])?;
        let space = sum(&[mul(64, n)?, mul(mul(16, width)?, sum(&[1, self.degree])?)?])?;
        let result = self.traversal_result(p, mode, width)?;
        Ok((result, charge(work, width, space), Meta::default()))
    }

    fn fixpoint(&self, p: &mut Proof, row: &Ty, params: &[&str]) -> Check<Stage> {
        let &[op, height, rounds, width] = params else {
            return Err("E_ARITY");
        };
        let h = number(height, 0, U32)?;
        let width = number(width, 1, self.n)?;
        let rounds = number(rounds, 1, U32)?;
        let potential = mul(self.n, h)?;
        let bound = sum(&[1, potential])?;
        need(bound <= rounds, "E_CONVERGENCE")?;
        p.debit(if matches!(op, "union" | "intersect") {
            16
        } else {
            256
        })?;
        let ty = element(row.field("seed")?, op, h)?;
        p.note("join_laws", op)?;
        let edges = mul(self.n, self.degree)?;
        self.scan(p, edges)?;
        p.rank("rounds", bound)?;
        progress(p, potential, rounds)?;
        let per = sum(&[1, mul(4, self.n)?, mul(2, edges)?])?;
        let work = sum(&[1, mul(per, bound)?])?;
        p.goal(
            "round_work",
            &[&[potential, -1, 0], &[0, per, -1]],
            &[mul(per, potential)?, 0, -1],
        )?;
        let space = sum(&[mul(32, self.n)?, mul(16, width)?])?;
        let out = list(self.n, self.n, ty)?;
        Ok((out, charge(work, width, space), Meta::default()))
    }
}

fn element(seed: &Ty, op: &str, h: i64) -> Check<Ty> {
    let join = Join::parse(op)?;
    join.check()?;
    let (lo, hi) = seed.range()?;
    need(lo >= 0, "E_SEED")?;
    if join.bitwise() {
        need((1..=63).contains(&h), "E_BITS")?;
        let shift = u32::try_from(h).map_err(|_| "E_BITS")?;
        let bits = 1_u64.checked_shl(shift).ok_or("E_BITS")?;
        let max = bits.checked_sub(1).ok_or("E_BITS")?;
        let max = i64::try_from(max).map_err(|_| "E_BITS")?;
        need(hi <= max, "E_BITS")?;
        Ok(Ty::Int(0, max))
    } else {
        need(hi <= h, "E_HEIGHT")?;
        Ok(seed.clone())
    }
}

fn pending(p: &mut Proof, n: i64) -> Check<()> {
    // Retired p, pending q and newly marked m are pairwise disjoint.
    let rows: &[&[i64]] = &[
        &[0, 1, 0, 0],
        &[-1, 0, 1, 0],
        &[0, 0, 0, 1],
        &[n, -1, -1, -1],
    ];
    p.goal("pending_nonnegative", rows, &[-1, 0, 1, 1])?;
    p.goal("pending_capacity", rows, &[sum(&[n, 1])?, 0, -1, -1])?;
    p.goal("remaining_work", rows, &[sum(&[n, -1])?, -1, 0, 0])?;
    p.goal("stack_capacity", rows, &[n, 0, -1, -1])
}

fn depth_step(p: &mut Proof, depth: i64) -> Check<()> {
    let rows: &[&[i64]] = &[
        &[0, 1, 0],
        &[sum(&[depth, -1])?, -1, 0],
        &[-1, -1, 1],
        &[1, 1, -1],
    ];
    p.goal("depth_upper", rows, &[depth, 0, -1])?;
    p.goal("depth_lower", rows, &[0, 0, 1])
}

fn progress(p: &mut Proof, max: i64, rounds: i64) -> Check<()> {
    // k productive rounds imply a total rank mass m >= k. Every changed
    // component adds at least one. The final equality check costs one round.
    let base: &[&[i64]] = &[&[0, 1, 0], &[0, -1, 0], &[0, 0, 1], &[max, 0, -1]];
    p.goal("mass_base", base, &[0, -1, 1])?;
    if max > 0 {
        let rows: &[&[i64]] = &[
            &[0, 1, 0, 0],
            &[0, -1, 1, 0],
            &[-1, 0, -1, 1],
            &[max, 0, 0, -1],
        ];
        p.goal("mass_step", rows, &[-1, -1, 0, 1])?;
        p.goal("mass_descent", rows, &[-1, 0, -1, 1])?;
        p.goal("mass_safe", rows, &[sum(&[max, -1])?, -1, 0, 0])?;
    }
    let rows: &[&[i64]] = &[&[0, 1, 0], &[0, -1, 1], &[max, 0, -1]];
    p.goal("final_check", rows, &[sum(&[rounds, -1])?, -1, 0])
}

pub(super) fn apply(ctx: &mut Context<'_>, op: &str, args: &[&str]) -> Check<Stage> {
    let (id, params) = args.split_first().ok_or("E_ARITY")?;
    let rows = ctx.input(id)?;
    let graph = Graph::parse(rows, op == "fixpoint")?;
    match op {
        "traverse" => graph.traverse(ctx.proof, params),
        "fixpoint" => graph.fixpoint(ctx.proof, rows.list()?.2, params),
        _ => Err("E_OPERATOR"),
    }
}
