use crate::{
    Check, Cost, Env, Json, Proof, Ty, call, expr, flow, ident, need, number, ops, schemas, split,
};
use std::collections::{BTreeMap, BTreeSet};
mod coverage;
mod dag;
type Output = (Ty, Cost, ops::Meta, Vec<String>);
const U32: i64 = 4_294_967_295;

pub(crate) fn header(line: &str) -> Check<(i64, i64, &str)> {
    let (_, args) = call(line.strip_prefix("flow ").ok_or("E_HEADER")?)?;
    let [seconds, cap, name] = args.as_slice() else {
        return Err("E_HEADER");
    };
    ident(name)?;
    Ok((
        number(seconds.strip_suffix('s').ok_or("E_TIME")?, 1, U32)?,
        number(cap, 1, U32)?,
        name,
    ))
}
fn signature<'a>(line: &'a str, root: &str) -> Check<(&'a str, &'a str)> {
    let rest = line
        .strip_prefix("fn ")
        .and_then(|s| s.strip_suffix("@plan"))
        .ok_or("E_PLAN")?;
    let (name, signature) = rest.split_once("(in:").ok_or("E_FN")?;
    need(root == name, "E_ROOT")?;
    let (arg, post) = signature.split_once(")->").ok_or("E_SCHEMA")?;
    ident(arg)?;
    ident(post)?;
    Ok((arg, post))
}

pub(super) fn compile(source: &str, host: &Json, p: &mut Proof) -> Check<Cost> {
    host.keys(&["profile", "approved", "types", "limits", "grants"])?;
    let lim = host.key("limits")?;
    lim.keys(&[
        "work",
        "lanes",
        "space",
        "sends",
        "fuel",
        "max_bytes",
        "seconds",
    ])?;
    let mut lines = source.lines();
    let (seconds, cap, root) = header(lines.next().ok_or("E_HEADER")?)?;
    need(
        seconds <= lim.key("seconds")?.int()? && cap <= lim.key("max_bytes")?.int()?,
        "E_LIMIT",
    )?;
    let (arg, post) = signature(lines.next().ok_or("E_FN")?, root)?;
    let types = schemas(host, cap)?;
    need(types.len() == if arg == post { 1 } else { 2 }, "E_SCHEMA")?;
    let input = types.get(arg).ok_or("E_INPUT")?;
    let total = Cost {
        space: input.size()?,
        ..Cost::default()
    };
    let mut ctx = Plan {
        visited: crate::coverage::Ledger::default(),
        p,
        grants: host.key("grants")?.object()?,
        cap,
        seconds,
        total,
        types: Env::from([("in".into(), input.clone())]),
        meta: BTreeMap::new(),
        ranks: BTreeMap::from([("in".to_owned(), 0)]),
        edges: Vec::new(),
        used: BTreeSet::new(),
        calls: BTreeSet::new(),
        domains: BTreeMap::new(),
    };
    let result = lines
        .next_back()
        .and_then(|s| s.strip_prefix("return "))
        .ok_or("E_RETURN")?;
    ident(result)?;
    for line in lines {
        ctx.binding(line)?;
    }
    let total = ctx.close(result, types.get(post).ok_or("E_POST")?, lim)?;
    coverage::required(source)?.reconcile(ctx.visited, p)?;
    Ok(total)
}
struct Plan<'a> {
    visited: crate::coverage::Ledger,
    p: &'a mut Proof,
    grants: &'a BTreeMap<String, Json>,
    cap: i64,
    seconds: i64,
    total: Cost,
    types: Env,
    meta: BTreeMap<String, ops::Meta>,
    ranks: BTreeMap<String, i64>,
    edges: Vec<(String, Vec<String>)>,
    used: BTreeSet<String>,
    calls: BTreeSet<String>,
    domains: BTreeMap<String, bool>,
}
fn sum(x: i64, y: i64) -> Check<i64> {
    x.checked_add(y).ok_or("E_OVERFLOW")
}
fn charge(p: &mut Proof, key: &str, acc: &mut i64, v: i64) -> Check<()> {
    need(v >= 0, "E_CHARGE")?;
    let n = sum(*acc, v)?;
    if v > 0 {
        p.goal(
            key,
            &[&[*acc, -1, 0], &[v, 0, -1], &[0, 1, 0], &[0, 0, 1]],
            &[n, -1, -1],
        )?;
    }
    *acc = n;
    Ok(())
}
impl Plan<'_> {
    fn binding(&mut self, line: &str) -> Check<()> {
        let (name, rhs) = line
            .strip_prefix("let ")
            .and_then(|s| s.split_once('='))
            .ok_or("E_BINDING")?;
        ident(name)?;
        need(!self.types.contains_key(name), "E_SHADOW")?;
        let stages = split(rhs, "|>")?;
        need(!stages.is_empty() && stages.len() <= 128, "E_PIPE")?;
        let mut it = stages.iter().peekable();
        let mut prev = None;
        if let Some(&&first) = it.peek()
            && ident(first).is_ok()
        {
            need(stages.len() > 1, "E_CALL")?;
            prev = Some(first.to_owned());
            it.next();
        }
        let mut index = 0usize;
        for _ in 0..stages.len() {
            let Some(s) = it.next() else {
                break;
            };
            let (op, mut args) = call(s)?;
            need(!args.iter().any(|a| private(a)), "E_PRIVATE")?;
            if let Some(k) = prev.as_deref() {
                args.insert(0, k);
            }
            let id = if it.peek().is_some() {
                format!("{name}.{index}")
            } else {
                name.to_owned()
            };
            self.node(&id, op, &args)?;
            prev = Some(id);
            index = index.checked_add(1).ok_or("E_SIZE")?;
        }
        Ok(())
    }
    fn node(&mut self, id: &str, op: &str, args: &[&str]) -> Check<()> {
        need(
            self.edges.len() < 1024 && !self.types.contains_key(id),
            "E_SIZE",
        )?;
        self.p.note("binding", id)?;
        self.p.note("op", op)?;
        let (ty, mut cost, meta, mut deps) = self.apply(id, op, args)?;
        ty.fits(self.cap)?;
        need(!deps.is_empty() && cost.work > 0, "E_UNMETERED")?;
        self.visited.add(format!("{id} op {op} {args:?}"))?;
        for (i, d) in deps.iter().enumerate() {
            self.visited.add(format!("{id} input {i} {d}"))?;
        }
        deps.sort();
        deps.dedup();
        let mut rank = 0;
        for d in &deps {
            rank = rank.max(sum(1, *self.ranks.get(d).ok_or("E_DEP")?)?);
        }
        for d in &deps {
            let r = *self.ranks.get(d).ok_or("E_DEP")?;
            need(crate::proof::policy::edge(r, rank), "E_RANK")?;
            self.p.note("edge", d)?;
            let index = self.p.count();
            self.p.goal(
                "edge",
                &[&[r, -1, 0], &[rank.checked_neg().ok_or("E_RANGE")?, 0, 1]],
                &[-1, -1, 1],
            )?;
            self.p.edge_at(index, r, rank)?;
            self.visited.add(format!("{id} edge {d}"))?;
        }
        cost.space = sum(cost.space, ty.size()?)?;
        self.p.note(
            "stage",
            &format!(
                "{id} {op} rank={rank} deps={} work={} lanes={} space={} sends={}",
                deps.join(","),
                cost.work,
                cost.lanes,
                cost.space,
                cost.sends
            ),
        )?;
        charge(self.p, "work", &mut self.total.work, cost.work)?;
        charge(self.p, "lanes", &mut self.total.lanes, cost.lanes)?;
        charge(self.p, "space", &mut self.total.space, cost.space)?;
        charge(self.p, "sends", &mut self.total.sends, cost.sends)?;
        self.edges.push((id.into(), deps));
        self.ranks.insert(id.into(), rank);
        self.meta.insert(id.into(), meta);
        self.types.insert(id.into(), ty);
        Ok(())
    }
    fn close(&mut self, result: &str, post: &Ty, lim: &Json) -> Check<Cost> {
        need(
            !self.edges.is_empty() && self.value(result)?.subset(post),
            "E_POST",
        )?;
        let mut live = BTreeSet::from([result]);
        for (id, deps) in self.edges.iter().rev() {
            need(live.contains(id.as_str()), "E_UNUSED")?;
            live.extend(deps.iter().map(String::as_str));
        }
        need(self.used.len() == self.grants.len(), "E_UNUSED_GRANT")?;
        let t = self.total;
        let start = self.p.count();
        for (key, n) in [
            ("work", t.work),
            ("lanes", t.lanes),
            ("space", t.space),
            ("sends", t.sends),
        ] {
            let cap = lim.key(key)?.int()?;
            need(crate::proof::policy::fits(0, n, cap), "E_BUDGET")?;
            self.p.goal(key, &[&[n, -1], &[0, 1]], &[cap, -1])?;
        }
        self.p.budgets(
            start,
            lim,
            &[
                ("work", t.work),
                ("lanes", t.lanes),
                ("space", t.space),
                ("sends", t.sends),
            ],
        )?;
        Ok(t)
    }
    fn value(&self, name: &str) -> Check<&Ty> {
        self.types.get(name).ok_or("E_REFERENCE")
    }
}
fn private(arg: &str) -> bool {
    arg.split_once('.')
        .is_some_and(|(a, b)| ident(a).is_ok() && b.bytes().all(|c| c.is_ascii_digit()))
}
