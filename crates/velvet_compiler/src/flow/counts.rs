//! Per-invocation resource charges. Loops serialize, map and fork retain nested windows.
use super::*;

#[derive(Default, Clone, Copy)]
pub(super) struct Metrics {
    pub visits: i64,
    pub loops: i64,
    pub processors: i64,
    pub sends: i64,
    pub lanes: i64,
    pub branches: i64,
    pub waits: i64,
    pub delay_s: i64,
    pub retries: i64,
    pub observations: i64,
    pub beats: i64,
    pub tokens: i64,
    pub reads: i64,
    pub checks: i64,
    pub slots: i64,
}
#[derive(Default)]
pub(super) struct Local<'s> {
    pub metrics: Metrics,
    pub children: Vec<&'s str>,
    pub times: i64,
    pub concurrency: i64,
}

pub(super) fn add(a: i64, b: i64) -> R<i64> {
    a.checked_add(b).ok_or("E_OVERFLOW")
}
fn sum(values: &[i64]) -> R<i64> {
    values.iter().copied().try_fold(0, add)
}

pub(super) fn product(a: i64, b: i64, p: &mut Proof) -> R<i64> {
    let result = a.checked_mul(b).ok_or("E_OVERFLOW")?;
    if a > 0 && b > 0 {
        let prior = a.checked_sub(1).ok_or("E_BOUND")?;
        let rows: &[&[i64]] = &[&[prior, -1, 0, 0], &[0, b, -1, 0], &[b, 0, 0, -1]];
        p.goal("repeat.step", rows, &[b, b, -1, -1])?;
        // Charge k completed calls at b plus the next call.
        p.goal("repeat.limit", rows, &[result, 0, -1, -1])?;
        p.goal(
            "repeat.coefficient",
            &[&[0, b, -1], &[a, -1, 0]],
            &[result, 0, -1],
        )?;
    }
    Ok(result)
}

pub(super) fn window(c: i64, p: &mut Proof) -> R<()> {
    p.rank("window", c)?;
    let last = c.checked_sub(1).ok_or("E_WINDOW")?;
    let before: &[&[i64]] = &[&[0, 1, 0], &[0, 0, 1], &[last, -1, -1]];
    p.goal("ordered.launch", before, &[last, -1, -1])?;
    let ready: &[&[i64]] = &[&[0, 1, 0], &[-1, 0, 1], &[c, -1, -1]];
    p.goal("ordered.retire", ready, &[add(c, 1)?, -1, -1])?;
    p.goal("ordered.nonnegative", ready, &[-1, 1, 1])
}

impl Metrics {
    fn combine(
        self,
        rhs: Self,
        f: fn(i64, i64) -> R<i64>,
        peak: fn(i64, i64) -> R<i64>,
    ) -> R<Self> {
        Ok(Self {
            visits: f(self.visits, rhs.visits)?,
            loops: f(self.loops, rhs.loops)?,
            processors: f(self.processors, rhs.processors)?,
            sends: f(self.sends, rhs.sends)?,
            lanes: peak(self.lanes, rhs.lanes)?,
            branches: f(self.branches, rhs.branches)?,
            waits: f(self.waits, rhs.waits)?,
            delay_s: f(self.delay_s, rhs.delay_s)?,
            retries: f(self.retries, rhs.retries)?,
            observations: f(self.observations, rhs.observations)?,
            beats: f(self.beats, rhs.beats)?,
            tokens: f(self.tokens, rhs.tokens)?,
            reads: f(self.reads, rhs.reads)?,
            checks: f(self.checks, rhs.checks)?,
            slots: peak(self.slots, rhs.slots)?,
        })
    }

    fn charge(self, n: i64, c: i64, p: &mut Proof) -> R<Self> {
        Ok(Self {
            visits: product(n, self.visits, p)?,
            loops: product(n, self.loops, p)?,
            processors: product(n, self.processors, p)?,
            sends: product(n, self.sends, p)?,
            lanes: product(c, self.lanes, p)?,
            branches: product(n, self.branches, p)?,
            waits: product(n, self.waits, p)?,
            delay_s: crate::proof::coverage::delay(n, self.delay_s).ok_or("E_OVERFLOW")?,
            retries: product(n, self.retries, p)?,
            observations: product(n, self.observations, p)?,
            beats: product(n, self.beats, p)?,
            tokens: product(n, self.tokens, p)?,
            reads: product(n, self.reads, p)?,
            checks: product(n, self.checks, p)?,
            slots: product(c, self.slots, p)?,
        })
    }

    pub(super) fn finish(self, ctx: &mut Context<'_, '_>) -> R<Cost> {
        let recoveries = ctx.limit("recoveries")?;
        let lookups = product(self.sends, ctx.limit("lookups_per_intent")?, ctx.proof)?;
        let frames = sum(&[1, self.loops, self.processors, self.branches])?;
        let two = product(2, self.sends, ctx.proof)?;
        let timers = sum(&[1, self.waits, self.retries, two, self.beats])?;
        let handles = sum(&[
            frames,
            self.processors,
            self.branches,
            self.sends,
            timers,
            self.tokens,
            lookups,
            self.observations,
        ])?;
        let core = sum(&[
            self.visits,
            self.reads,
            self.checks,
            self.loops,
            self.retries,
            self.waits,
            self.beats,
        ])?;
        let pairs = sum(&[
            frames,
            self.processors,
            self.branches,
            self.observations,
            two,
            lookups,
            timers,
            handles,
        ])?;
        let logical = add(core, product(2, pairs, ctx.proof)?)?;
        let work = sum(&[
            logical,
            product(recoveries, logical, ctx.proof)?,
            recoveries,
        ])?;
        ctx.proof.delay_s =
            crate::proof::coverage::delay(add(1, recoveries)?, self.delay_s).ok_or("E_OVERFLOW")?;
        self.enforce(work, handles, ctx)
    }

    fn enforce(self, work: i64, handles: i64, ctx: &mut Context<'_, '_>) -> R<Cost> {
        let start = ctx.proof.count();
        for (key, value) in [
            ("node_visits", self.visits),
            ("processors", self.processors),
            ("loop_iterations", self.loops),
            ("sends", self.sends),
            ("worker_lanes", self.lanes),
            ("handles", handles),
            ("scheduling_units", work),
        ] {
            let ceiling = ctx.limit(key)?;
            need(value <= ceiling, "E_BUDGET")?;
            ctx.proof
                .goal(key, &[&[value, -1], &[0, 1]], &[ceiling, -1])?;
            ctx.proof.note(key, &value.to_string())?;
        }
        ctx.proof.budgets(
            start,
            ctx.host.key("limits")?,
            &[
                ("node_visits", self.visits),
                ("processors", self.processors),
                ("loop_iterations", self.loops),
                ("sends", self.sends),
                ("worker_lanes", self.lanes),
                ("handles", handles),
                ("scheduling_units", work),
            ],
        )?;
        Ok(Cost {
            work,
            lanes: self.lanes,
            space: ctx.limit("max_bytes")?,
            sends: self.sends,
        })
    }
}

fn maximum(a: i64, b: i64) -> R<i64> {
    Ok(a.max(b))
}

pub(super) fn resolve<'s>(
    graph: &str,
    g: &Graph<'s>,
    order: Vec<(&'s str, Local<'s>)>,
    children: &BTreeMap<&str, Metrics>,
    ctx: &mut Context<'_, '_>,
) -> R<Metrics> {
    let p = &mut *ctx.proof;
    let mut suffix = BTreeMap::new();
    for (key, local) in order.into_iter().rev() {
        let mut own = local.metrics;
        for child in local.children {
            let cost = children.get(child).ok_or("E_OWNERSHIP")?;
            let repeated = cost.charge(local.times, local.concurrency, p)?;
            own = own.combine(repeated, add, add)?;
        }
        own.lanes = own.lanes.max(1);
        own.visits = add(own.visits, 1)?;
        let mut tail = Metrics::default();
        let mut height = 0_i64;
        for (i, target) in g
            .nodes
            .get(key)
            .ok_or("E_NODE")?
            .targets()
            .into_iter()
            .enumerate()
        {
            let &(cost, h) = suffix.get(target).ok_or("E_EDGE")?;
            tail = tail.combine(cost, maximum, maximum)?;
            height = height.max(add(h, 1)?);
            let index = p.count();
            p.goal(
                "dag.successor",
                &[&[h, -1, 0], &[height.checked_neg().ok_or("E_BOUND")?, 0, 1]],
                &[-1, -1, 1],
            )?;
            p.edge_at(index, h, height)?;
            ctx.visited
                .add(format!("{graph}.{key} rank {i} {target}"))?;
        }
        suffix.insert(key, (own.combine(tail, add, maximum)?, height));
        p.note("height", &format!("{key}:{height}"))?;
    }
    suffix.get(g.start).map(|x| x.0).ok_or("E_START")
}
