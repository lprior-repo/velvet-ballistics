//! Reserve, complete, and retire an ordered stream against shared credits.
use super::{Context, Meta, Stage, U32, Window, charge, list, mul, neg, sum};
use crate::{Check, Env, Proof, Ty, need, number};

fn credits(p: &mut Proof, w: i64) -> Check<()> {
    need((1..=U32).contains(&w), "E_WIDTH")?;
    let last = sum(&[w, -1])?;
    let push: &[&[i64]] = &[&[0, 1], &[last, -1]];
    let pop: &[&[i64]] = &[&[-1, 1], &[w, -1]];
    p.goal("reserve.lower", push, &[1, 1])?;
    p.goal("reserve.upper", push, &[last, -1])?;
    p.goal("retire.lower", pop, &[-1, 1])?;
    p.goal("retire.upper", pop, &[sum(&[w, 1])?, -1])?;
    // Completion transfers an existing credit (pending,ready) to ready.
    let step: &[&[i64]] = &[&[-1, 1, 0], &[0, 0, 1], &[w, -1, -1]];
    p.goal("complete.pending", step, &[-1, 1, 0])?;
    p.goal("complete.ready", step, &[last, 0, -1])?;
    // For q reserved positions require pending + ready <= q <= w.
    let rows: &[&[i64]] = &[
        &[w, -1, 0, 0],
        &[0, 1, -1, -1],
        &[0, 0, 1, 0],
        &[0, 0, 0, 1],
    ];
    p.goal("pending.bound", rows, &[w, 0, -1, 0])?;
    p.goal("ready.bound", rows, &[w, 0, 0, -1])
}

impl Window {
    fn new(slots: i64) -> Self {
        Self { slots, shards: 1 }
    }

    fn read(ctx: &Context<'_>, id: &str) -> Check<Self> {
        ctx.tags.get(id).and_then(|m| m.stream).ok_or("E_STREAM")
    }

    fn reserve(self, p: &mut Proof, xs: Ty, work: i64, lanes: i64, extra: i64) -> Check<Stage> {
        need((1..=self.slots).contains(&lanes), "E_WINDOW")?;
        credits(p, self.slots)?;
        super::progress::queue(p, work)?;
        if work > 0 {
            p.rank("retire", work)?;
        }
        let (_, _, item) = xs.list()?;
        let slot = sum(&[24, item.size()?])?;
        let space = sum(&[extra, mul(self.slots, slot)?, mul(16, self.shards)?])?;
        let meta = Meta {
            compacted: false,
            stream: Some(self),
        };
        Ok((xs, charge(sum(&[1, work])?, lanes, space), meta))
    }

    fn partition(self, ctx: &mut Context<'_>, xs: &Ty, key: &str, k: &str) -> Check<Stage> {
        let (_, n, item) = xs.list()?;
        let ty = ctx.expression(key, "x", item)?;
        let (lo, hi) = ty.range()?;
        need(lo >= 0, "E_PARTITION")?;
        let shards = number(k, 1, 10_000)?;
        // No balance assumption. Any shard may receive every element.
        shrink(ctx.proof, "shard.skew", n)?;
        ctx.proof
            .note("route", &format!("key={lo}..{hi} modulus={shards} max={n}"))?;
        Self { shards, ..self }.reserve(ctx.proof, xs.clone(), n, 1, mul(4, n)?)
    }

    fn transfer(
        self,
        ctx: &mut Context<'_>,
        xs: &Ty,
        op: &str,
        f: &str,
        lane: &str,
    ) -> Check<Stage> {
        let (lo, n, item) = xs.list()?;
        let ty = ctx.expression(f, "x", item)?;
        let lanes = number(lane, 1, 10_000)?;
        let projected = if op == "filter" {
            need(matches!(ty, Ty::Bool | Ty::Exact(_)), "E_FILTER")?;
            shrink(ctx.proof, "filter.bound", n)?;
            list(0, n, item.clone())?
        } else {
            need(op == "map", "E_OPERATOR")?;
            list(lo, n, ty)?
        };
        let bytes = sum(&[mul(self.slots, item.size()?)?, mul(4, n)?])?;
        self.reserve(ctx.proof, projected, n, lanes, bytes)
    }

    fn combine(self, ctx: &mut Context<'_>, op: &str, left: &Ty, id: &str) -> Check<Stage> {
        let right = ctx.input(id)?;
        let width = self.slots.min(Self::read(ctx, id)?.slots);
        let (a, b, x) = left.list()?;
        let (c, d, y) = right.list()?;
        let work = sum(&[b, d])?;
        let result = if op == "zip" {
            need(a == b && b == c && c == d, "E_ZIP")?;
            ctx.proof
                .goal("zip.equal", &[&[neg(a)?, 1, 0], &[d, 0, -1]], &[0, 1, -1])?;
            ctx.proof
                .goal("zip.reverse", &[&[b, -1, 0], &[neg(c)?, 0, 1]], &[0, -1, 1])?;
            let fields = Env::from([
                ("left".to_owned(), x.clone()),
                ("right".to_owned(), y.clone()),
            ]);
            list(a, b, Ty::Record(fields))?
        } else {
            need(op == "merge", "E_OPERATOR")?;
            ctx.proof
                .goal("merge.bound", &[&[b, -1, 0], &[d, 0, -1]], &[work, -1, -1])?;
            list(sum(&[a, c])?, work, x.join(y)?)?
        };
        Self::new(width).reserve(ctx.proof, result, work, 1, sum(&[x.size()?, y.size()?])?)
    }
}

fn shrink(p: &mut Proof, label: &str, n: i64) -> Check<()> {
    p.goal(label, &[&[n, -1, 0], &[0, 1, -1], &[0, 0, 1]], &[n, 0, -1])
}

fn finish(ctx: &mut Context<'_>, xs: &Ty, reducer: Option<&str>) -> Check<Stage> {
    let (lo, n, item) = xs.list()?;
    let ty = match reducer {
        None => xs.clone(),
        Some("count") => Ty::Int(lo, n),
        Some("any" | "all") if matches!(item, Ty::Bool | Ty::Exact(_)) => Ty::Bool,
        Some("min" | "max") if lo > 0 && matches!(item, Ty::Int(..)) => item.clone(),
        Some("sum") if matches!(item, Ty::Int(..)) => ctx.expression("fold(in,0,a+x)", "in", xs)?,
        _ => return Err("E_REDUCE"),
    };
    if n > 0 {
        ctx.proof.rank("drain", n)?;
    }
    let cost = charge(sum(&[1, n])?, 1, ty.size()?);
    Ok((ty, cost, Meta::default()))
}

pub(super) fn apply(ctx: &mut Context<'_>, op: &str, args: &[&str]) -> Check<Stage> {
    let (id, params) = args.split_first().ok_or("E_ARITY")?;
    let xs = ctx.input(id)?;
    let (lo, n, _) = xs.list()?;
    if let ("stream", [max]) = (op, params) {
        let maximum = number(max, 1, U32)?;
        need(n <= maximum, "E_STREAM_LIMIT")?;
        ctx.proof.goal(
            "source.maximum",
            &[&[n, -1], &[neg(lo)?, 1]],
            &[maximum, -1],
        )?;
        return Window::new(1).reserve(ctx.proof, xs.clone(), n, 1, 0);
    }
    let window = Window::read(ctx, id)?;
    match (op, params) {
        ("window", [w]) => {
            let next = Window {
                slots: number(w, 1, U32)?,
                ..window
            };
            next.reserve(ctx.proof, xs.clone(), n, 1, 0)
        }
        ("partition", [key, k]) => window.partition(ctx, xs, key, k),
        ("map" | "filter", [f, w]) => window.transfer(ctx, xs, op, f, w),
        ("map" | "filter", [f]) => window.transfer(ctx, xs, op, f, "1"),
        ("zip" | "merge", [right]) => window.combine(ctx, op, xs, right),
        ("reduce", [f]) => finish(ctx, xs, Some(f)),
        ("collect", []) => finish(ctx, xs, None),
        _ => Err("E_OPERATOR"),
    }
}
